//! Passes a connection from one enqueue to the next.
//!
//! The pool asks a connection whether it still works each time it gets it back, a round trip during
//! which nobody has it. One that has just queued a job is known to work. While all are in use, it goes
//! straight to an enqueue that waits for one.
use std::{
    collections::VecDeque,
    future::{poll_fn, Future},
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Context, Poll, Waker},
    time::Duration,
};

use sqlx::{pool::PoolConnection, PgPool, Postgres};
use tokio::time::timeout;

use super::Login;

/// After so many enqueues in a row a connection goes back to the pool, where others wait for it too.
const TURNS: u8 = 16;

/// A connection, and how many enqueues have had it since it left the pool.
pub(super) struct Passed {
    pub(super) conn: PoolConnection<Postgres>,
    turns: u8,
}

/// An enqueue that waits for a connection, from the pool and from the relay. It never has one of each:
/// it may not be polled again, and could give back neither.
struct Caller(Mutex<State>);

enum State {
    Waits {
        opening: Pin<Box<dyn Future<Output = sqlx::Result<PoolConnection<Postgres>>> + Send>>,
        login: Arc<Login>,
        waker: Waker,
    },
    Passed(Passed),
    /// It has a connection, or gave up.
    Gone,
}

impl Caller {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_gone(&self) -> bool {
        matches!(*self.state(), State::Gone)
    }

    fn poll(&self, cx: &mut Context<'_>) -> Poll<sqlx::Result<Passed>> {
        let mut state = self.state();
        let taken = if let State::Waits { opening, waker, .. } = &mut *state {
            waker.clone_from(cx.waker());
            let opened = std::task::ready!(opening.as_mut().poll(cx));
            opened.map(|conn| Passed { conn, turns: 0 })
        } else {
            match std::mem::replace(&mut *state, State::Gone) {
                State::Passed(passed) => return Poll::Ready(Ok(passed)),
                _ => Err(sqlx::Error::PoolClosed),
            }
        };
        *state = State::Gone;
        drop(state);
        Poll::Ready(taken)
    }

    /// Hands it `passed`, or returns that if it does not wait any more.
    fn give(&self, passed: Passed) -> Option<Passed> {
        let mut state = self.state();
        if !matches!(*state, State::Waits { .. }) {
            return Some(passed);
        }
        let waited = std::mem::replace(&mut *state, State::Passed(passed));
        drop(state);
        if let State::Waits {
            opening,
            login,
            waker,
        } = waited
        {
            // The connection it had opened goes to the pool, which would stay small otherwise.
            super::lock(&login).detach_all();
            drop(opening);
            waker.wake();
        }
        None
    }
}

/// Ends the wait of a caller with the future that waits.
struct Wait(Arc<Caller>);

impl Drop for Wait {
    fn drop(&mut self) {
        let waited = std::mem::replace(&mut *self.0.state(), State::Gone);
        drop(waited);
    }
}

/// The enqueues that wait for a connection.
#[derive(Default)]
pub(super) struct Relay(Mutex<VecDeque<Arc<Caller>>>);

impl Relay {
    /// An idle connection, or the first to become free or to be opened within `limit`. It is not asked
    /// whether its server is still there.
    pub(super) async fn take(&self, pool: &PgPool, limit: Duration) -> sqlx::Result<Passed> {
        if let Some(conn) = pool.try_acquire() {
            return Ok(Passed { conn, turns: 0 });
        }
        let login = Arc::new(Login::default());
        let opening = Box::pin({
            let (pool, login) = (pool.clone(), login.clone());
            async move { super::wait_or_open(&pool, &login).await }
        });
        let wait = Wait(Arc::new(Caller(Mutex::new(State::Waits {
            opening,
            login,
            waker: Waker::noop().clone(),
        }))));
        {
            let mut waiting = self.waiting();
            // Those who gave up have waited the longest.
            while waiting.front().is_some_and(|caller| caller.is_gone()) {
                waiting.pop_front();
            }
            waiting.push_back(wait.0.clone());
        }
        timeout(limit, poll_fn(|cx| wait.0.poll(cx)))
            .await
            .unwrap_or(Err(sqlx::Error::PoolTimedOut))
    }

    /// Gives a connection that has just done its work to the enqueue that has waited the longest, or
    /// back to the pool.
    pub(super) fn pass(&self, mut passed: Passed) {
        passed.turns += 1;
        while passed.turns < TURNS {
            let Some(next) = self.waiting().pop_front() else {
                return;
            };
            // It had a connection of the pool first, or gave up.
            let Some(unwanted) = next.give(passed) else {
                return;
            };
            passed = unwanted;
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.waiting().len()
    }

    fn waiting(&self) -> MutexGuard<'_, VecDeque<Arc<Caller>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
