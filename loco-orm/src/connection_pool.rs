//! `Db::connection_pool()`: the pool as Rails' `ConnectionPool` shows it.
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

pub use crate::driver::reaper::{BoxFuture, Maintainable, Reaper, ReaperThread};
pub use crate::driver::slots::TransactionKind;
use crate::driver::slots::{Clock, Identity, LeaseOps, PoolOps, Tweak};
#[cfg(feature = "sqlite")]
pub use crate::driver::sqlite_link::transactions_on_worker;
use crate::error::Result;

/// Rails `ActiveRecord.permanent_connection_checkout`: what `Base.connection` does when it would make the lease permanent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermanentCheckout {
    /// `true`: it is an alias of `lease_connection`.
    Allowed,
    /// `:deprecated`: allowed, and reported ([`PoolHandle::connection`] says so).
    Deprecated,
    /// `:disallowed`: an error.
    Disallowed,
}

static PERMANENT_CHECKOUT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Rails `ActiveRecord.permanent_connection_checkout = ..`.
pub fn set_permanent_connection_checkout(mode: PermanentCheckout) {
    PERMANENT_CHECKOUT.store(
        match mode {
            PermanentCheckout::Allowed => 0,
            PermanentCheckout::Deprecated => 1,
            PermanentCheckout::Disallowed => 2,
        },
        std::sync::atomic::Ordering::Release,
    );
}

/// `ActiveRecord.permanent_connection_checkout`.
#[must_use]
pub fn permanent_connection_checkout() -> PermanentCheckout {
    match PERMANENT_CHECKOUT.load(std::sync::atomic::Ordering::Acquire) {
        1 => PermanentCheckout::Deprecated,
        2 => PermanentCheckout::Disallowed,
        _ => PermanentCheckout::Allowed,
    }
}

/// One slot of the pool (Rails: one connection of `pool.connections`).
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// How long a checkout waits for a slot before it times out.
    pub checkout_timeout: Duration,
}

const fn info_of(s: &crate::driver::slots::SlotInfo) -> ConnectionInfo {
    ConnectionInfo {
        id: s.id,
        in_use: s.in_use,
        connected: s.connected,
        connection_age: s.connection_age,
        seconds_since_last_activity: s.seconds_since_last_activity,
        seconds_idle: s.seconds_idle,
        allow_preconnect: s.allow_preconnect,
        verified: s.verified,
        pool_jitter: s.pool_jitter,
    }
}

/// A handle on a [`Db`](crate::Db)'s pool.
#[derive(Clone)]
pub struct PoolHandle {
    pool: Arc<crate::driver::Pool>,
    /// [`Db::pool_id`](crate::Db::pool_id), for the errors of the pool.
    id: Option<u64>,
    /// From a pinned [`Db`](crate::Db): its connections are not for the code under test.
    pinned: bool,
}

impl PoolHandle {
    pub(crate) fn new(pool: crate::driver::Pool, id: Option<u64>, pinned: bool) -> Self {
        Self {
            pool: Arc::new(pool),
            id,
            pinned,
        }
    }

    /// `result`, its error naming this pool.
    fn named<T>(&self, result: Result<T>) -> Result<T> {
        result.map_err(|error| match self.id {
            Some(id) => error.in_pool(id),
            None => error,
        })
    }

    /// The pool, to take a connection out of it.
    fn lending(&self) -> Result<&dyn PoolOps> {
        if self.pinned {
            return Err(crate::exec::pinned::refused("a pool checkout"));
        }
        Ok(self.ops())
    }

    fn ops(&self) -> &dyn PoolOps {
        self.pool.ops()
    }

    /// Rails `pool.connections`.
    #[must_use]
    pub fn connections(&self) -> Vec<ConnectionInfo> {
        self.ops().slots().iter().map(info_of).collect()
    }

    /// Rails `pool.send(:sequential_maintenance, select) { |conn| .. }`, stepped: each [`Maintenance::step`] takes out
    /// the first idle connection `select` accepts (it is shown the connection and how many are available), shows it
    /// to `visit` as in use, and returns it.
    pub fn sequential_maintenance(
        &self,
        select: impl Fn(&ConnectionInfo, usize) -> bool + Send + Sync + 'static,
        visit: impl Fn(
                ConnectionInfo,
                usize,
            ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
            + Send
            + Sync
            + 'static,
    ) -> Maintenance {
        Maintenance {
            pool: self.clone(),
            done: Vec::new(),
            select: Box::new(select),
            visit: Box::new(visit),
            pending: true,
        }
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
            lease: Some(self.named(self.lending()?.checkout().await)?),
        })
    }

    /// [`checkout`](Self::checkout) with its own timeout (Rails `pool.checkout(timeout)`).
    pub async fn checkout_within(&self, timeout: Duration) -> Result<PoolConnection> {
        Ok(PoolConnection {
            lease: Some(self.named(self.lending()?.checkout_within(timeout).await)?),
        })
    }

    /// Rails `pool.checkin(conn)`: give the slot back (dropping the connection does the same).
    pub fn checkin(&self, conn: PoolConnection) {
        drop(conn);
    }

    /// Rails `pool.lease_connection`: the slot this task holds, checked out (not connected) on the first ask and kept
    /// until [`release_connection`](Self::release_connection) or [`LeasedConnection::close`]. The next ask from the same
    /// task is the same slot; another task gets its own.
    ///
    /// # Errors
    /// `Error::PoolTimeout` when no slot frees in time; `Error::ConnectionLost` on a pool whose `automatic_reconnect` is off and
    /// that was disconnected.
    pub async fn lease_connection(&self) -> Result<LeasedConnection> {
        let id = self.named(self.lending()?.lease_connection().await)?;
        Ok(LeasedConnection {
            pool: self.clone(),
            id,
        })
    }

    /// Rails `pool.release_connection`: this task's lease goes back to the pool.
    pub fn release_connection(&self) {
        self.ops().release_connection();
    }

    /// Rails `pool.active_connection?`: this task holds a lease.
    #[must_use]
    pub fn active_connection(&self) -> bool {
        self.ops().active_connection()
    }

    /// Rails `pool.with_connection { |conn| .. }`: the task's lease, or one for the block when it holds none; a lease the
    /// block made and did not keep (`lease_connection`) goes back when it ends.
    pub async fn with_connection<R>(
        &self,
        f: impl AsyncFnOnce(&LeasedConnection) -> R,
    ) -> Result<R> {
        let (id, leased_here) = self.named(self.lending()?.begin_with_connection().await)?;
        let conn = LeasedConnection {
            pool: self.clone(),
            id,
        };
        let out = f(&conn).await;
        self.ops().end_with_connection(leased_here);
        Ok(out)
    }

    /// Rails `pool.with_connection(prevent_permanent_checkout: true) { .. }`: like [`with_connection`](Self::with_connection), but a
    /// [`lease_connection`](Self::lease_connection) inside does not make the lease permanent: the task's lease is as sticky after
    /// the block as it was before it (a lease kept earlier stays; one the block made goes back).
    pub async fn with_connection_preventing_permanent<R>(
        &self,
        f: impl AsyncFnOnce(&LeasedConnection) -> R,
    ) -> Result<R> {
        let sticky_was = self.ops().lease_sticky();
        let (id, leased_here) = self.named(self.lending()?.begin_with_connection().await)?;
        let conn = LeasedConnection {
            pool: self.clone(),
            id,
        };
        let out = f(&conn).await;
        self.ops().set_lease_sticky(sticky_was.unwrap_or(false));
        self.ops().end_with_connection(leased_here);
        Ok(out)
    }

    /// Rails `ActiveRecord::Base.connection`, an alias of [`lease_connection`](Self::lease_connection) that the application can
    /// deprecate or forbid ([`set_permanent_connection_checkout`]): in `Deprecated` the answer says whether this call is the one
    /// that would make the lease permanent; in `Disallowed` that is an error. Inside
    /// [`with_connection_preventing_permanent`](Self::with_connection_preventing_permanent) it never is, and the lease stays temporary.
    ///
    /// # Errors
    /// `Error::Database` (Rails `ActiveRecordError`, "Called `ActiveRecord::Base.connection` ...") in `Disallowed` mode when the call would make the lease
    /// permanent; otherwise as [`lease_connection`](Self::lease_connection).
    pub async fn connection(&self, preventing_permanent: bool) -> Result<(LeasedConnection, bool)> {
        let mode = permanent_connection_checkout();
        let makes_permanent = !preventing_permanent && self.ops().lease_sticky() != Some(true);
        if makes_permanent && mode == PermanentCheckout::Disallowed {
            // Rails `ActiveRecordError`: nothing in the database caused it, and no statement was running.
            return Err(crate::error::Error::Database(crate::error::DatabaseError {
                code: None,
                message: "Called `ActiveRecord::Base.connection` which is disallowed; use `with_connection` or `lease_connection`"
                    .to_owned(),
                dialect: crate::error::Dialect::Sqlite,
                statement: None,
            connection_pool: None,
                binds: None,
            }));
        }
        let conn = if preventing_permanent {
            let (id, ()) = (
                self.named(self.lending()?.begin_with_connection().await)?.0,
                (),
            );
            LeasedConnection {
                pool: self.clone(),
                id,
            }
        } else {
            self.lease_connection().await?
        };
        Ok((
            conn,
            makes_permanent && mode == PermanentCheckout::Deprecated,
        ))
    }

    /// Rails `pool.remove(conn)` of a leased connection: the slot leaves the pool, and its holder loses the lease.
    pub fn remove_connection(&self, conn: &LeasedConnection) {
        self.ops().remove_leased(conn.id);
    }

    /// Rails `pool.checkout_timeout = ..`.
    pub fn set_checkout_timeout(&self, timeout: Duration) {
        self.ops().set_checkout_timeout(timeout);
    }

    /// Rails `@max_connections` (`None` is unlimited).
    pub fn set_max_connections(&self, max: Option<usize>) {
        self.ops().set_max(max);
    }

    /// Rails `pool.automatic_reconnect = ..`.
    pub fn set_automatic_reconnect(&self, on: bool) {
        self.ops().set_automatic_reconnect(on);
    }

    /// Rails `pool.connected?`: some slot has a live connection.
    #[must_use]
    pub fn connected(&self) -> bool {
        self.connections().iter().any(|c| c.connected)
    }

    /// Rails `pool.permanent_lease?`: this task holds no lease that is a block's, or an error's, to give back.
    #[must_use]
    pub fn permanent_lease(&self) -> bool {
        self.ops().permanent_lease()
    }

    /// Rails `pool.pin_connection!(lock_thread)`: from now on every checkout and lease is this one connection, which
    /// has a transaction open (a savepoint when pinned already). `lock_thread` gives it a real lock until the last
    /// unpin.
    pub async fn pin_connection(&self, lock_thread: bool) -> Result<()> {
        self.ops().pin_connection(lock_thread).await
    }

    /// Rails `pool.unpin_connection!`: roll the pin's transaction back. `true` when it was still open; `false`
    /// when something committed or rolled it back first.
    ///
    /// # Errors
    /// `Error::Configuration` ("There isn't a pinned connection") when nothing is pinned.
    pub async fn unpin_connection(&self) -> Result<bool> {
        self.ops().unpin_connection().await
    }

    /// Rails `AbstractAdapter.set_callback(:checkout, :after, ..)`: runs when this task leases a new connection; an
    /// error is the lease's error and leaves no lease behind.
    pub fn set_after_checkout(&self, hook: Option<Arc<dyn Fn() -> Result<()> + Send + Sync>>) {
        self.ops().set_after_checkout(hook);
    }

    /// Rails `AbstractAdapter.set_callback(:checkin, :before, ..)`: runs when `disconnect` takes a connection that is
    /// in use; an error is reported and the disconnect goes on.
    pub fn set_before_checkin(&self, hook: Option<Arc<dyn Fn() -> Result<()> + Send + Sync>>) {
        self.ops().set_before_checkin(hook);
    }

    /// Runs for each connection `disconnect` closes, with the slot's number (Rails `connection.disconnect!`); an error
    /// is reported and the disconnect goes on.
    pub fn set_on_disconnect(&self, hook: Option<Arc<dyn Fn(u64) -> Result<()> + Send + Sync>>) {
        self.ops().set_on_disconnect(hook);
    }

    /// Rails `ActiveSupport.error_reporter.subscribe`: told of each error the pool handled and went on from, with its
    /// source (`"active_record.connection_pool"`).
    pub fn set_error_reporter(
        &self,
        reporter: Option<Arc<dyn Fn(&crate::error::Error, &str) + Send + Sync>>,
    ) {
        self.ops().set_reporter(reporter);
    }

    /// Awaited before each connection the pool opens (Rails tests patch `new_connection` to hold connecting threads).
    pub fn set_before_connect(
        &self,
        gate: Option<
            Arc<
                dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
                    + Send
                    + Sync,
            >,
        >,
    ) {
        self.ops().set_before_connect(gate);
    }

    /// Rails `pool.reaper.frequency`, in seconds: how often the pool is maintained in the background; `None` when it is not.
    #[must_use]
    pub fn reaper_frequency(&self) -> Option<f64> {
        self.ops().reaper_frequency()
    }

    /// The pool as the reaper maintains it (for [`Reaper::registered`] and [`Reaper::discard_pool`]).
    #[must_use]
    pub fn maintainable(&self) -> std::sync::Arc<dyn Maintainable> {
        self.ops().maintainable()
    }

    /// Rails `pool.discard!`: the pool is done; its connections close and the reaper forgets it. Reaping and flushing
    /// it afterwards do nothing.
    pub async fn discard(&self) {
        self.ops().discard().await;
    }

    /// Rails `pool.discarded?`.
    #[must_use]
    pub fn discarded(&self) -> bool {
        self.ops().is_closed()
    }

    /// Rails `pool.role`.
    #[must_use]
    pub fn role(&self) -> String {
        self.ops().identity().role
    }

    /// Rails `pool.shard`.
    #[must_use]
    pub fn shard(&self) -> String {
        self.ops().identity().shard
    }

    /// The environment the pool was made for (Rails `db_config.env_name`).
    #[must_use]
    pub fn env_name(&self) -> String {
        self.ops().identity().env_name
    }

    /// Name the pool's environment, role and shard (Rails `PoolConfig.new(Base, db_config, role, shard)`).
    pub fn set_identity(&self, env_name: &str, role: &str, shard: &str) {
        self.ops().set_identity(Identity {
            env_name: env_name.to_owned(),
            role: role.to_owned(),
            shard: shard.to_owned(),
        });
    }

    /// Rails `pool.inspect`: the environment, role and (unless it is the default) shard; never the settings, which
    /// hold the credentials.
    #[must_use]
    pub fn inspect(&self) -> String {
        let id = self.ops().identity();
        let shard = if id.shard == "default" {
            String::new()
        } else {
            format!(" shard=:{}", id.shard)
        };
        format!(
            "#<loco_orm::connection_pool::PoolHandle env_name=\"{}\" role=:{}{shard}>",
            id.env_name, id.role
        )
    }

    /// Rails `pool.automatic_reconnect`.
    #[must_use]
    pub fn automatic_reconnect(&self) -> bool {
        self.ops().settings().automatic_reconnect
    }

    /// Rails `pool.size` (`max_connections`); `None` is unlimited.
    #[must_use]
    pub fn size(&self) -> Option<usize> {
        self.ops().settings().max
    }

    /// Rails `pool.flush(minimum_idle)`: close the slots idle at least `minimum_idle` seconds, keeping
    /// `min_connections` slots unless `minimum_idle` is zero or less. Returns how many closed. `None` does nothing.
    pub async fn flush(&self, minimum_idle: Option<f64>) -> usize {
        self.ops().flush(minimum_idle).await
    }

    /// Rails `pool.flush!`: close every idle slot, and stop keeping the minimum until the pool is used again.
    /// Rails `disconnect`: wait (up to the checkout timeout) for every connection to come back, then close them all;
    /// `Error::ExclusiveConnectionTimeout` if some did not.
    pub async fn disconnect(&self) -> Result<()> {
        self.named(self.ops().disconnect_all(false, false).await)
    }

    /// Rails `disconnect!`: as [`disconnect`](Self::disconnect), but connections still leased after the timeout are
    /// taken from their holders.
    pub async fn disconnect_all(&self) {
        let _ = self.ops().disconnect_all(true, false).await;
    }

    /// Rails `clear_reloadable_connections`: close the connections marked
    /// [`PoolHandle::mark_requires_reloading`]; the rest stay.
    pub async fn clear_reloadable_connections(&self) -> Result<()> {
        self.named(self.ops().disconnect_all(false, true).await)
    }

    /// Rails `clear_reloadable_connections!`.
    pub async fn clear_reloadable_connections_all(&self) {
        let _ = self.ops().disconnect_all(true, true).await;
    }

    /// Close every idle connection now, whatever its age; the number closed.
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

    /// Rails `requires_reloading!`: `clear_reloadable_connections` closes slot `id`.
    pub fn mark_requires_reloading(&self, id: u64) {
        self.ops().tweak(id, Tweak::Reloadable(true));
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
    #[allow(clippy::expect_used, reason = "invariant documented at use")]
    fn lease(&self) -> &dyn LeaseOps {
        self.lease
            .as_deref()
            // invariant: only `Drop` takes the lease out.
            .expect("a pool connection holds its lease until it is dropped")
    }

    /// The slot's number in [`PoolHandle::connections`].
    #[must_use]
    pub fn id(&self) -> u64 {
        self.lease().id()
    }

    /// Rails `connect!` / `verify!`: connect the slot if it is not, ping it if it was idle a while.
    #[allow(clippy::expect_used, reason = "invariant documented at use")]
    pub async fn connect(&mut self) -> Result<()> {
        self.lease
            .as_mut()
            // invariant: only `Drop` takes the lease out.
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
    #[allow(clippy::expect_used, reason = "invariant documented at use")]
    pub async fn active(&mut self) -> bool {
        self.lease
            .as_mut()
            // invariant: only `Drop` takes the lease out.
            .expect("a pool connection holds its lease until it is dropped")
            .ping()
            .await
    }

    /// The server's process number for the connection (PostgreSQL `pg_backend_pid()`); `None` where the
    /// server has none or the slot is not connected.
    #[allow(clippy::expect_used, reason = "invariant documented at use")]
    pub async fn backend_pid(&mut self) -> Option<i64> {
        self.lease
            .as_mut()
            // invariant: only `Drop` takes the lease out.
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

    /// Rails `pool.remove(conn)`: the slot leaves the pool instead of going back to it. The connection stays with its
    /// holder (`in_use?` is still true) until [`RemovedConnection::close`].
    #[must_use]
    pub fn remove(mut self) -> RemovedConnection {
        let lease = self.lease.take().map(|mut lease| {
            lease.detach();
            lease
        });
        RemovedConnection { lease }
    }
}

/// A connection taken out of the pool with [`PoolConnection::remove`]: nobody can check it out, but whoever removed
/// it still holds it.
pub struct RemovedConnection {
    lease: Option<Box<dyn LeaseOps>>,
}

impl RemovedConnection {
    /// Rails `connection.in_use?` of a removed connection: held until closed.
    #[must_use]
    pub fn in_use(&self) -> bool {
        self.lease.is_some()
    }

    /// Rails `connection.close` of a removed connection: the holder lets it go, and it is closed.
    pub fn close(&mut self) {
        self.lease = None;
    }
}

impl Drop for RemovedConnection {
    fn drop(&mut self) {
        self.close();
    }
}

impl std::fmt::Debug for PoolConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoolConnection")
            .field("id", &self.id())
            .finish()
    }
}

/// A slot a task leased from the pool ([`PoolHandle::lease_connection`], [`PoolHandle::with_connection`]): a view of the
/// slot, not its owner; the pool keeps the lease.
#[derive(Clone)]
pub struct LeasedConnection {
    pool: PoolHandle,
    id: u64,
}

impl LeasedConnection {
    /// The slot's number in [`PoolHandle::connections`].
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// The slot as the pool lists it now; `None` once it left the pool.
    #[must_use]
    pub fn info(&self) -> Option<ConnectionInfo> {
        self.pool
            .connections()
            .into_iter()
            .find(|c| c.id == self.id)
    }

    /// Rails `in_use?`.
    #[must_use]
    pub fn in_use(&self) -> bool {
        self.info().is_some_and(|i| i.in_use)
    }

    /// Rails `connection.role`: the pool's.
    #[must_use]
    pub fn role(&self) -> String {
        self.pool.role()
    }

    /// Rails `connection.shard`: the pool's.
    #[must_use]
    pub fn shard(&self) -> String {
        self.pool.shard()
    }

    /// Rails `connection.current_transaction`.
    #[must_use]
    pub fn current_transaction(&self) -> TransactionKind {
        self.pool.ops().transaction_kind(self.id)
    }

    /// Rails `connection.lock`: the number of the pin's lock, `None` for the `NullLock`. Two locks are the same
    /// lock when the numbers are.
    #[must_use]
    pub fn lock(&self) -> Option<u64> {
        self.pool.ops().lock_of(self.id)
    }

    /// Rails `connection.commit_transaction` of the pinned connection's outermost transaction.
    pub async fn commit_transaction(&self) -> Result<()> {
        self.pool.ops().end_pinned_transaction(self.id, true).await
    }

    /// Rails `connection.rollback_transaction` of the pinned connection's outermost transaction.
    pub async fn rollback_transaction(&self) -> Result<()> {
        self.pool.ops().end_pinned_transaction(self.id, false).await
    }

    /// Rails `connected?`.
    #[must_use]
    pub fn connected(&self) -> bool {
        self.info().is_some_and(|i| i.connected)
    }

    /// Rails `connect!`.
    pub async fn connect(&self) -> Result<()> {
        self.pool.ops().connect_leased(self.id).await
    }

    /// Rails `connection.close`: the lease goes back to the pool.
    pub fn close(&self) {
        self.pool.ops().close_leased(self.id);
    }
}

#[allow(clippy::missing_fields_in_debug, reason = "identifying fields only")]
impl std::fmt::Debug for LeasedConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LeasedConnection")
            .field("id", &self.id)
            .finish()
    }
}

type SelectFn = Box<dyn Fn(&ConnectionInfo, usize) -> bool + Send + Sync>;
type VisitFn = Box<
    dyn Fn(ConnectionInfo, usize) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
        + Send
        + Sync,
>;

/// A maintenance pass over the pool's idle connections, one connection per step (Rails `sequential_maintenance`,
/// whose rounds an executor schedules one after another).
pub struct Maintenance {
    pool: PoolHandle,
    done: Vec<u64>,
    select: SelectFn,
    visit: VisitFn,
    pending: bool,
}

impl Maintenance {
    /// Whether another round is scheduled: true until a round finds nothing left to do.
    #[must_use]
    pub const fn pending(&self) -> bool {
        self.pending
    }

    /// One round: `true` when it maintained a connection.
    pub async fn step(&mut self) -> bool {
        let select = &self.select;
        let visit = &self.visit;
        let worked = self
            .pool
            .ops()
            .maintenance_step(
                &mut self.done,
                &|slot, n| select(&info_of(slot), n),
                &|slot, n| visit(info_of(&slot), n),
            )
            .await;
        self.pending = worked;
        worked
    }

    /// Run the rounds until nothing is left (Rails with no async executor).
    pub async fn run(&mut self) {
        while self.step().await {}
    }
}
