//! Passes a connection from one enqueue to the next.
//!
//! The pool asks a connection whether it still works each time it gets it back, a round trip during
//! which nobody has it. One that has just queued a job is known to work. While all are in use, it goes
//! straight to an enqueue that waits for one.
use std::{
    collections::VecDeque,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use sqlx::{pool::PoolConnection, PgPool, Postgres};
use tokio::{sync::oneshot, task::JoinSet, time::timeout};

/// After so many enqueues in a row a connection goes back to the pool, where others wait for it too.
const TURNS: u8 = 16;

/// A connection, and how many enqueues have had it since it left the pool.
pub(super) struct Passed {
    pub(super) conn: PoolConnection<Postgres>,
    turns: u8,
}

/// The enqueues that wait for a connection.
#[derive(Default)]
pub(super) struct Relay(Mutex<VecDeque<oneshot::Sender<Passed>>>);

impl Relay {
    /// An idle connection, or the first to become free or to be opened within `limit`. It is not asked
    /// whether its server is still there.
    pub(super) async fn take(&self, pool: &PgPool, limit: Duration) -> sqlx::Result<Passed> {
        let from_pool = |conn| Passed { conn, turns: 0 };
        if let Some(conn) = pool.try_acquire() {
            return Ok(from_pool(conn));
        }
        let (sender, passed) = oneshot::channel();
        {
            let mut waiting = self.waiting();
            // Those who gave up have waited the longest.
            while waiting.front().is_some_and(oneshot::Sender::is_closed) {
                waiting.pop_front();
            }
            waiting.push_back(sender);
        }
        let either = async {
            let mut login = JoinSet::new();
            tokio::select! {
                biased;
                Ok(passed) = passed => {
                    // The connection it had opened goes to the pool, which would stay small otherwise.
                    login.detach_all();
                    Ok(passed)
                }
                opened = super::wait_or_open(pool, &mut login) => opened.map(from_pool),
            }
        };
        timeout(limit, either)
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
            match next.send(passed) {
                Ok(()) => return,
                // It had a connection of the pool first, or gave up.
                Err(unwanted) => passed = unwanted,
            }
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.waiting().len()
    }

    fn waiting(&self) -> MutexGuard<'_, VecDeque<oneshot::Sender<Passed>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
