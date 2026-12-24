//! # Clock
//!
//! The application's notion of "now", so that time-dependent rules (token
//! expiry, reset links, cache TTLs, session lifetimes) can be tested by moving
//! time instead of sleeping. This is Loco's version of Rails' `travel_to` and
//! `freeze_time`.
//!
//! Read the time through the clock:
//!
//! ```rust,ignore
//! // anywhere with a ctx
//! if sent_at + chrono::Duration::minutes(15) < ctx.clock.now() { /* expired */ }
//! // code without a ctx (a model method called from a handler)
//! let expired = loco_rs::clock::now() > self.expires_at;
//! ```
//!
//! and move it in tests (feature `testing`):
//!
//! ```rust,ignore
//! ctx.clock.travel(chrono::Duration::hours(2));
//! ctx.clock.travel_to(Utc.with_ymd_and_hms(2030, 1, 1, 0, 0, 0).unwrap());
//! ctx.clock.freeze();
//! ctx.clock.travel_back();
//! ```
//!
//! A [`Clock`] is a shared handle: every clone (the one on the
//! [`AppContext`](crate::app::AppContext), the ones the cache drivers hold)
//! sees the same travel. Each booted test app builds its own, so parallel
//! tests do not see each other's travel.
//!
//! [`now`] reads the clock of the request, task or worker job being run: the
//! router runs every request (its streaming body included), and boot runs
//! every task and job, inside [`Clock::scope`] with the app's clock, and
//! [`crate::spawn`] carries it into a spawned future. Outside a scope (a bare
//! `tokio::spawn`, a unit test) it is the wall clock; wrap the call in
//! [`Clock::scope`] to put it on a test clock.
use std::{
    future::Future,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    time::Instant,
};

use chrono::{DateTime, Utc};

tokio::task_local! {
    static CURRENT: Clock;
}

/// The current time on the clock of the request (or [`Clock::scope`]) being
/// run, or the wall clock outside one.
///
/// Use this where there is no `ctx` at hand — a model method, a view helper.
/// With a `ctx`, `ctx.clock.now()` is the same time.
#[must_use]
pub fn now() -> DateTime<Utc> {
    CURRENT.try_with(Clock::now).unwrap_or_else(|_| Utc::now())
}

/// The clock of the request (or [`Clock::scope`]) being run, if any.
pub(crate) fn current() -> Option<Clock> {
    CURRENT.try_with(Clock::clone).ok()
}

/// A source of the current time that tests can stop and move.
///
/// In production it is the system clock. With the `testing` feature it
/// gains [`freeze`](Self::freeze), [`travel`](Self::travel),
/// [`travel_to`](Self::travel_to) and [`travel_back`](Self::travel_back). As
/// in Rails, a clock that has travelled stands still until
/// [`travel_back`](Self::travel_back).
#[derive(Clone, Debug, Default)]
pub struct Clock {
    state: Arc<State>,
}

#[derive(Debug, Default)]
struct State {
    /// Set while `at` holds a time; checked first so the system clock never
    /// takes the lock.
    frozen: AtomicBool,
    /// The frozen time and the monotonic instant that goes with it.
    at: Mutex<Option<(DateTime<Utc>, Instant)>>,
}

impl Clock {
    /// The system clock.
    #[must_use]
    pub fn system() -> Self {
        Self::default()
    }

    /// The current time on this clock.
    #[must_use]
    pub fn now(&self) -> DateTime<Utc> {
        self.frozen().map_or_else(Utc::now, |(at, _)| at)
    }

    /// The current time on this clock, as Unix seconds.
    #[must_use]
    pub fn timestamp(&self) -> i64 {
        self.now().timestamp()
    }

    /// A monotonic instant on this clock, for measuring TTLs. While the clock
    /// is frozen it stands still, and travelling moves it by the same amount
    /// as [`now`](Self::now).
    #[must_use]
    pub fn instant(&self) -> Instant {
        self.frozen()
            .map_or_else(Instant::now, |(_, instant)| instant)
    }

    /// Runs `future` with this clock as the one [`now`] reads.
    ///
    /// The router already does this for every request. Use it in a test that
    /// calls a model or other ctx-less code directly:
    ///
    /// ```rust,ignore
    /// ctx.clock.travel(chrono::Duration::minutes(31));
    /// let found = ctx.clock.scope(User::find_by_reset_token(token)).await;
    /// ```
    #[allow(clippy::future_not_send)]
    pub fn scope<F: Future>(&self, future: F) -> impl Future<Output = F::Output> + use<F> {
        CURRENT.scope(self.clone(), future)
    }

    /// Runs `f` with this clock as the one [`now`] reads: the synchronous
    /// [`scope`](Self::scope), for code polled outside the request's future
    /// (a streaming response body).
    pub(crate) fn sync_scope<R>(&self, f: impl FnOnce() -> R) -> R {
        CURRENT.sync_scope(self.clone(), f)
    }

    fn lock(&self) -> MutexGuard<'_, Option<(DateTime<Utc>, Instant)>> {
        self.state.at.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn frozen(&self) -> Option<(DateTime<Utc>, Instant)> {
        if !self.state.frozen.load(Ordering::Acquire) {
            return None;
        }
        *self.lock()
    }
}

#[cfg(any(test, feature = "testing"))]
impl Clock {
    /// Stops the clock at the current time (Rails: `freeze_time`). A frozen
    /// clock stays where it is.
    pub fn freeze(&self) {
        self.set(|current| current);
    }

    /// Moves the clock by `by` (negative goes back) and stops it there
    /// (Rails: `travel`).
    ///
    /// # Panics
    ///
    /// When the resulting time is out of `chrono`'s range.
    pub fn travel(&self, by: chrono::Duration) {
        self.set(|(at, instant)| (at + by, shift(instant, by)));
    }

    /// Moves the clock to `to` and stops it there (Rails: `travel_to`).
    ///
    /// [`now`](Self::now) lands exactly on `to`. [`instant`](Self::instant)
    /// (what the in-memory cache measures TTLs with) moves by the same
    /// distance when the platform can represent that, and otherwise stays
    /// where it was: travelling far into the past (before the machine
    /// booted, say) leaves it unmoved, so cache TTLs then follow only the
    /// travel made from there on.
    ///
    /// # Panics
    ///
    /// When the distance to `to` is out of `chrono`'s range.
    pub fn travel_to(&self, to: DateTime<Utc>) {
        self.set(|(at, instant)| (to, shift(instant, to - at)));
    }

    /// Returns to the system clock (Rails: `travel_back`).
    pub fn travel_back(&self) {
        self.state.frozen.store(false, Ordering::Release);
        *self.lock() = None;
    }

    fn set(&self, f: impl FnOnce((DateTime<Utc>, Instant)) -> (DateTime<Utc>, Instant)) {
        let mut at = self.lock();
        let next = f(at.unwrap_or_else(|| (Utc::now(), Instant::now())));
        *at = Some(next);
        drop(at);
        self.state.frozen.store(true, Ordering::Release);
    }
}

/// `instant` moved by `by`, or left alone when that is outside what the
/// platform's `Instant` can hold (before boot, say).
#[cfg(any(test, feature = "testing"))]
fn shift(instant: Instant, by: chrono::Duration) -> Instant {
    if by < chrono::Duration::zero() {
        (-by)
            .to_std()
            .ok()
            .and_then(|d| instant.checked_sub(d))
            .unwrap_or(instant)
    } else {
        by.to_std()
            .ok()
            .and_then(|d| instant.checked_add(d))
            .unwrap_or(instant)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone};

    use super::*;

    #[test]
    fn system_clock_tracks_wall_time() {
        let clock = Clock::system();
        let before = Utc::now();
        let now = clock.now();
        assert!(before <= now && now <= Utc::now());
        let before = Instant::now();
        let instant = clock.instant();
        assert!(before <= instant && instant <= Instant::now());
    }

    #[test]
    fn freeze_stops_the_clock() {
        let clock = Clock::system();
        clock.freeze();
        let at = clock.now();
        let instant = clock.instant();
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(clock.now(), at);
        assert_eq!(clock.instant(), instant);
        // Freezing again keeps the time.
        clock.freeze();
        assert_eq!(clock.now(), at);
    }

    #[test]
    fn travel_moves_and_stops_the_clock() {
        let clock = Clock::system();
        clock.freeze();
        let (at, instant) = (clock.now(), clock.instant());
        clock.travel(Duration::hours(2));
        assert_eq!(clock.now(), at + Duration::hours(2));
        assert_eq!(
            clock.instant().duration_since(instant),
            std::time::Duration::from_secs(7200)
        );
        clock.travel(Duration::minutes(-30));
        assert_eq!(clock.now(), at + Duration::minutes(90));
        assert_eq!(
            clock.instant().duration_since(instant),
            std::time::Duration::from_secs(5400)
        );
    }

    #[test]
    fn travel_to_sets_the_time() {
        let clock = Clock::system();
        let to = Utc.with_ymd_and_hms(2030, 1, 1, 0, 0, 0).unwrap();
        clock.travel_to(to);
        assert_eq!(clock.now(), to);
        assert_eq!(clock.timestamp(), to.timestamp());
        let instant = clock.instant();
        clock.travel_to(to + Duration::seconds(10));
        assert_eq!(
            clock.instant().duration_since(instant),
            std::time::Duration::from_secs(10)
        );
    }

    #[test]
    fn travel_back_returns_to_wall_time() {
        let clock = Clock::system();
        clock.travel(Duration::days(365));
        clock.travel_back();
        let before = Utc::now();
        let now = clock.now();
        assert!(before <= now && now <= Utc::now());
    }

    #[test]
    fn clones_share_the_travel() {
        let clock = Clock::system();
        let other = clock.clone();
        let to = Utc.with_ymd_and_hms(2031, 6, 1, 12, 0, 0).unwrap();
        other.travel_to(to);
        assert_eq!(clock.now(), to);
        clock.travel_back();
        assert_ne!(other.now(), to);
        // A separately built clock is not affected.
        clock.travel_to(to);
        assert_ne!(Clock::system().now(), to);
    }

    #[tokio::test]
    async fn free_now_reads_the_scoped_clock() {
        let to = Utc.with_ymd_and_hms(2030, 1, 1, 0, 0, 0).unwrap();
        let clock = Clock::system();
        clock.travel_to(to);

        // Outside a scope: wall time.
        assert_ne!(now(), to);
        // Inside: the scoped clock, across awaits.
        let seen = clock
            .scope(async {
                tokio::task::yield_now().await;
                now()
            })
            .await;
        assert_eq!(seen, to);
        // Travel during the scope is seen too, since the clock is shared.
        let seen = clock
            .scope(async {
                clock.travel(Duration::seconds(5));
                now()
            })
            .await;
        assert_eq!(seen, to + Duration::seconds(5));
    }
}
