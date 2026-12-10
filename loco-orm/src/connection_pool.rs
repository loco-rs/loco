//! `Db::connection_pool()`: the pool as Rails' `ConnectionPool` shows it (D2312).
//!
//! A pool holds *slots*, Rails' adapter objects: a slot exists before it is connected, remembers when it
//! connected, when it last talked to the server and when it was last returned, and may be told to
//! connect ahead of use. The handle lists them ([`PoolHandle::connections`]), counts them
//! ([`PoolHandle::stat`]) and runs the maintenance Rails' reaper runs ([`PoolHandle::flush`],
//! [`retire_old_connections`](PoolHandle::retire_old_connections),
//! [`keep_alive`](PoolHandle::keep_alive), [`preconnect`](PoolHandle::preconnect),
//! [`prepopulate`](PoolHandle::prepopulate)). Times are seconds of the pool's monotonic clock, which a
//! test may replace ([`PoolHandle::set_clock`]).

use std::sync::Arc;
use std::time::Duration;

use crate::driver::slots::{Clock, LeaseOps, PoolOps, Tweak};
use crate::error::Result;

/// One slot of the pool (Rails: one connection of `pool.connections`).
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionInfo {
    /// The slot's number, stable while it lives.
    pub id: u64,
    /// `connection.in_use?`.
    pub in_use: bool,
    /// `connection.connected?`: the slot has a live connection.
    pub connected: bool,
    /// Seconds since it connected (`connection_age`); `None` when not connected; infinite after
    /// [`PoolHandle::recycle`].
    pub connection_age: Option<f64>,
    /// Seconds since it last talked to the server (`seconds_since_last_activity`).
    pub seconds_since_last_activity: Option<f64>,
    /// Seconds since it was returned (`seconds_idle`); zero while in use.
    pub seconds_idle: f64,
    /// `allow_preconnect`: [`PoolHandle::preconnect`] may connect it.
    pub allow_preconnect: bool,
    /// `verified?`: it answered since it was last handed out.
    pub verified: bool,
    /// The share of a duration this slot gives up (`pool_jitter(x) = x * (1 - jitter)`).
    pub pool_jitter: f64,
}

/// Rails' `pool.stat`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionPoolStat {
    /// The pool's size; `None` is unlimited.
    pub size: Option<usize>,
    /// Slots, connected or not.
    pub connections: usize,
    /// Slots leased by a task that is alive.
    pub busy: usize,
    /// Slots leased by a task that is gone and not yet reaped.
    pub dead: usize,
    /// Slots not leased.
    pub idle: usize,
    /// Callers waiting for a slot.
    pub waiting: usize,
    pub checkout_timeout: Duration,
}

/// A handle on a [`Db`](crate::Db)'s pool.
#[derive(Clone)]
pub struct PoolHandle {
    pool: Arc<crate::driver::Pool>,
}

impl PoolHandle {
    pub(crate) fn new(pool: crate::driver::Pool) -> Self {
        Self {
            pool: Arc::new(pool),
        }
    }

    fn ops(&self) -> &dyn PoolOps {
        self.pool.ops()
    }

    /// Rails `pool.connections`.
    #[must_use]
    pub fn connections(&self) -> Vec<ConnectionInfo> {
        self.ops()
            .slots()
            .into_iter()
            .map(|s| ConnectionInfo {
                id: s.id,
                in_use: s.in_use,
                connected: s.connected,
                connection_age: s.connection_age,
                seconds_since_last_activity: s.seconds_since_last_activity,
                seconds_idle: s.seconds_idle,
                allow_preconnect: s.allow_preconnect,
                verified: s.verified,
                pool_jitter: s.pool_jitter,
            })
            .collect()
    }

    /// Rails `pool.stat`.
    #[must_use]
    pub fn stat(&self) -> ConnectionPoolStat {
        let s = self.ops().stat();
        ConnectionPoolStat {
            size: s.size,
            connections: s.connections,
            busy: s.busy,
            dead: s.dead,
            idle: s.idle,
            waiting: s.waiting,
            checkout_timeout: s.checkout_timeout,
        }
    }

    /// Rails `pool.checkout`: a slot, not yet connected ([`PoolConnection::connect`] connects it). Waits up to the
    /// pool's `checkout_timeout`, then `Error::PoolTimeout`. Dropping the connection checks it in.
    ///
    /// # Errors
    /// `Error::PoolTimeout` when no slot frees in time, `Error::PoolClosed` on a closed pool.
    pub async fn checkout(&self) -> Result<PoolConnection> {
        Ok(PoolConnection {
            lease: Some(self.ops().checkout().await?),
        })
    }

    /// [`checkout`](Self::checkout) with its own timeout (Rails `pool.checkout(timeout)`).
    ///
    /// # Errors
    /// As [`checkout`](Self::checkout).
    pub async fn checkout_within(&self, timeout: Duration) -> Result<PoolConnection> {
        Ok(PoolConnection {
            lease: Some(self.ops().checkout_within(timeout).await?),
        })
    }

    /// Rails `pool.checkin(conn)`: give the slot back (dropping the connection does the same).
    pub fn checkin(&self, conn: PoolConnection) {
        drop(conn);
    }

    /// Rails `pool.flush(minimum_idle)`: close the slots idle at least `minimum_idle` seconds, keeping
    /// `min_connections` slots unless `minimum_idle` is zero or less. Returns how many closed. `None` does nothing.
    pub async fn flush(&self, minimum_idle: Option<f64>) -> usize {
        self.ops().flush(minimum_idle).await
    }

    /// Rails `pool.flush!`: close every idle slot, and stop keeping the minimum until the pool is used again.
    pub async fn flush_all(&self) -> usize {
        self.ops().flush_all().await
    }

    /// Rails `pool.prepopulate`: make slots until `min_connections` exist, each allowed to preconnect.
    /// Returns how many it made. Nothing happens before the pool was used (`activate`).
    pub async fn prepopulate(&self) -> usize {
        self.ops().prepopulate().await
    }

    /// Rails `pool.preconnect`: connect the slots that may and are not connected. Returns how many it visited.
    pub async fn preconnect(&self) -> usize {
        self.ops().preconnect().await
    }

    /// Rails `pool.retire_old_connections(max_age)`: disconnect slots connected at least `max_age` (less each slot's
    /// jitter). `None` is the configured `max_age`, so no limit when none is set.
    pub async fn retire_old_connections(&self, max_age: Option<Duration>) -> usize {
        let max_age = max_age.or_else(|| self.ops().settings().max_age);
        self.ops().retire_old_connections(max_age).await
    }

    /// Rails `pool.keep_alive(threshold)`: ping slots silent longer than `threshold` (less each slot's jitter) and
    /// disconnect the ones that fail. `None` is the configured `keepalive`.
    pub async fn keep_alive(&self, threshold: Option<Duration>) -> usize {
        let threshold = threshold.or_else(|| self.ops().settings().keepalive);
        self.ops().keep_alive(threshold).await
    }

    /// Rails `pool.recycle!`: every connected slot counts as past `max_age`; old slots are retired.
    pub async fn recycle(&self) -> usize {
        self.ops().recycle().await
    }

    /// Rails `pool.reap`: give back what a task that is gone still holds.
    pub fn reap(&self) {
        self.ops().reap();
    }

    /// Rails `pool.activate`.
    pub fn activate(&self) {
        self.ops().activate();
    }

    /// Rails `pool.activated?`.
    #[must_use]
    pub fn activated(&self) -> bool {
        self.ops().activated()
    }

    /// The pool's clock in seconds (Rails `Process.clock_gettime(CLOCK_MONOTONIC)`).
    #[must_use]
    pub fn now(&self) -> f64 {
        self.ops().now()
    }

    /// Replace the pool's clock (a test moves time without sleeping).
    pub fn set_clock(&self, clock: impl Fn() -> f64 + Send + Sync + 'static) {
        let clock: Clock = Arc::new(clock);
        self.ops().set_clock(clock);
    }

    /// Set when slot `id` last talked to the server (Rails `instance_variable_set(:@last_activity, ..)`).
    pub fn set_last_activity(&self, id: u64, at: f64) {
        self.ops().tweak(id, Tweak::LastActivity(at));
    }

    /// Set when slot `id` connected (Rails `@connected_since`).
    pub fn set_connected_since(&self, id: u64, at: f64) {
        self.ops().tweak(id, Tweak::ConnectedSince(at));
    }

    /// Set slot `id`'s jitter (Rails `@pool_jitter`).
    pub fn set_pool_jitter(&self, id: u64, jitter: f64) {
        self.ops().tweak(id, Tweak::Jitter(jitter));
    }

    /// Set when slot `id` was last returned, in the pool's clock (Rails `instance_variable_set(:@idle_since, ..)`).
    pub fn set_idle_since(&self, id: u64, at: f64) {
        self.ops().set_idle_since(id, at);
    }
}

impl std::fmt::Debug for PoolHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoolHandle")
            .field("stat", &self.stat())
            .finish()
    }
}

/// A slot checked out of the pool (Rails: a leased adapter). Dropping it checks it in.
pub struct PoolConnection {
    lease: Option<Box<dyn LeaseOps>>,
}

impl PoolConnection {
    fn lease(&self) -> &dyn LeaseOps {
        self.lease
            .as_deref()
            .expect("a pool connection holds its lease until it is dropped")
    }

    /// The slot's number in [`PoolHandle::connections`].
    #[must_use]
    pub fn id(&self) -> u64 {
        self.lease().id()
    }

    /// Rails `connect!` / `verify!`: connect the slot if it is not, ping it if it was idle a while.
    ///
    /// # Errors
    /// The connection error, or `Error::PoolTimeout` when it cannot connect in time.
    pub async fn connect(&mut self) -> Result<()> {
        self.lease
            .as_mut()
            .expect("a pool connection holds its lease until it is dropped")
            .connect()
            .await
    }

    /// Rails `connected?`.
    #[must_use]
    pub fn connected(&self) -> bool {
        self.lease().connected()
    }

    /// Rails `allow_preconnect`.
    #[must_use]
    pub fn allow_preconnect(&self) -> bool {
        self.info().is_some_and(|i| i.allow_preconnect)
    }

    /// Rails `active?`: the connection answers a ping. A slot that is not connected is not active.
    pub async fn active(&mut self) -> bool {
        self.lease
            .as_mut()
            .expect("a pool connection holds its lease until it is dropped")
            .ping()
            .await
    }

    /// The server's process number for the connection (PostgreSQL `pg_backend_pid()`); `None` where the
    /// server has none or the slot is not connected.
    pub async fn backend_pid(&mut self) -> Option<i64> {
        self.lease
            .as_mut()
            .expect("a pool connection holds its lease until it is dropped")
            .backend_pid()
            .await
    }

    /// The slot as the pool lists it now.
    #[must_use]
    pub fn info(&self) -> Option<ConnectionInfo> {
        self.lease().info().map(|s| ConnectionInfo {
            id: s.id,
            in_use: s.in_use,
            connected: s.connected,
            connection_age: s.connection_age,
            seconds_since_last_activity: s.seconds_since_last_activity,
            seconds_idle: s.seconds_idle,
            allow_preconnect: s.allow_preconnect,
            verified: s.verified,
            pool_jitter: s.pool_jitter,
        })
    }

    /// A task that leased the slot and is gone without returning it (Rails: a dead thread): `stat` counts the slot as
    /// `dead` until [`PoolHandle::reap`] returns it.
    pub fn abandon(mut self) {
        if let Some(lease) = self.lease.take() {
            lease.abandon();
        }
    }

    /// Rails `pool.remove(conn)`: the slot leaves the pool instead of going back to it.
    pub fn remove(mut self) {
        if let Some(mut lease) = self.lease.take() {
            lease.discard();
        }
    }
}

impl std::fmt::Debug for PoolConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoolConnection")
            .field("id", &self.id())
            .finish()
    }
}
