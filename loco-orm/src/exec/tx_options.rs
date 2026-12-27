//! Transaction options: isolation level, read-only, deferrable, per-transaction
//! timeouts, laziness and retry. A [`TxOptions`] turns into the `BEGIN` text and the `SET
//! LOCAL` statements that follow it; nothing here talks to a driver.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher as _;
use std::time::Duration;

use crate::ast::{LockAst, LockStrength, LockWait};
use crate::driver::ControlText;
use crate::error::{Dialect, Error, Result};

/// A transaction isolation level (Rails `isolation: :read_committed`, ..). A closed set: a
/// level that does not exist (Rails `:unknown_level`, a `TransactionIsolationError` at run
/// time) does not compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Isolation {
    /// PostgreSQL runs it as `ReadCommitted`, as the standard allows. On SQLite it is the only level, and needs a shared-cache connection.
    ReadUncommitted,
    /// `READ COMMITTED`: each statement sees what was committed before it began.
    ReadCommitted,
    /// `REPEATABLE READ`: the transaction sees one snapshot.
    RepeatableRead,
    /// `SERIALIZABLE`: transactions behave as if they ran one after another.
    Serializable,
}

impl Isolation {
    /// The SQL spelling: `READ COMMITTED`.
    #[must_use]
    pub const fn sql(self) -> &'static str {
        match self {
            Self::ReadUncommitted => "READ UNCOMMITTED",
            Self::ReadCommitted => "READ COMMITTED",
            Self::RepeatableRead => "REPEATABLE READ",
            Self::Serializable => "SERIALIZABLE",
        }
    }
}

/// How often and how patiently [`Db::transaction_with`](crate::Db::transaction_with) runs a
/// block again after a retryable error (`Error::is_retryable`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    times: u32,
    base: Duration,
    max: Duration,
    deadline: Option<Duration>,
}

impl Retry {
    /// `n` more attempts after the first.
    #[must_use]
    pub const fn times(n: u32) -> Self {
        Self {
            times: n,
            base: Duration::from_millis(10),
            max: Duration::from_secs(1),
            deadline: None,
        }
    }

    /// A time budget for the whole retry sequence (Rails `retry_deadline`): once this much
    /// time has passed since the first attempt began, a failure surfaces instead of running
    /// the block again, whatever `times` is left. Default: none.
    #[must_use]
    pub const fn deadline(mut self, d: Duration) -> Self {
        self.deadline = Some(d);
        self
    }

    pub(crate) const fn deadline_budget(&self) -> Option<Duration> {
        self.deadline
    }

    /// Wait a random time up to `base * 2^attempt` (at most `max`) between attempts
    /// (full jitter). Default 10 ms .. 1 s.
    #[must_use]
    pub const fn backoff(mut self, base: Duration, max: Duration) -> Self {
        self.base = base;
        self.max = max;
        self
    }

    pub(crate) const fn attempts_after_first(&self) -> u32 {
        self.times
    }

    /// The pause before attempt `attempt` (1 is the first retry).
    pub(crate) fn pause(&self, attempt: u32) -> Duration {
        let ceiling = self
            .base
            .saturating_mul(1u32.checked_shl(attempt.min(20)).unwrap_or(u32::MAX))
            .min(self.max);
        let ceiling_nanos = u64::try_from(ceiling.as_nanos()).unwrap_or(u64::MAX).max(1);
        // Randomly keyed, not read from the clock: transactions that failed together would draw
        // nearly the same pause and meet again.
        let random = RandomState::new().hash_one(attempt);
        Duration::from_nanos(random % ceiling_nanos)
    }
}

/// The error type of a [`Db::transaction_with`](crate::Db::transaction_with) block can say
/// whether it carries a database error that may be retried.
pub trait AsDbError {
    /// The database error inside, if any.
    fn as_db_error(&self) -> Option<&Error>;
}

impl AsDbError for Error {
    fn as_db_error(&self) -> Option<&Error> {
        Some(self)
    }
}

/// What a transaction starts with. `TxOptions::new()` is a plain transaction.
///
/// ```
/// use loco_orm::{Isolation, TxOptions};
/// let options = TxOptions::new().isolation(Isolation::Serializable).read_only();
/// # let _ = options;
/// ```
#[derive(Clone, Debug, Default)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct TxOptions {
    isolation: Option<Isolation>,
    read_only: bool,
    deferrable: bool,
    immediate: bool,
    deferred: bool,
    lock_timeout: Option<Duration>,
    statement_timeout: Option<Duration>,
    retry: Option<Retry>,
    lazy: Option<bool>,
    not_joinable: bool,
    /// How `with_lock` locks its row, when not a plain `FOR UPDATE`.
    row_lock: Option<LockAst>,
}

impl TxOptions {
    /// A plain transaction.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The isolation level (PostgreSQL). On SQLite, which is always serializable and has
    /// no shared cache here, any level is `Error::TransactionIsolation` (as in Rails).
    /// Inside a transaction, `transaction_with` accepts only the level it already has.
    #[must_use]
    pub const fn isolation(mut self, level: Isolation) -> Self {
        self.isolation = Some(level);
        self
    }

    /// Rails `joinable: false`: the transaction, or the savepoint a nested block opens, is not
    /// joinable (`is_joinable()` answers `false`): a `transaction(..)` inside it runs in a
    /// savepoint instead of joining it. A test harness's fixture transaction is not joinable.
    #[must_use]
    pub const fn joinable(mut self, joinable: bool) -> Self {
        self.not_joinable = !joinable;
        self
    }

    /// `READ ONLY` (PostgreSQL; `Error::Unsupported` on SQLite): a write fails with
    /// `Error::ReadOnly`.
    #[must_use]
    pub const fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// `DEFERRABLE` (PostgreSQL, with `Serializable` and `read_only`; `Error::Unsupported`
    /// on SQLite).
    #[must_use]
    pub const fn deferrable(mut self) -> Self {
        self.deferrable = true;
        self
    }

    /// Take the write lock at `BEGIN`. SQLite does that for every transaction already
    /// (`BEGIN IMMEDIATE`); PostgreSQL writers do not exclude each other at `BEGIN`, so it
    /// changes nothing there. Spelled out so portable code can say what it needs.
    #[must_use]
    pub const fn immediate(mut self) -> Self {
        self.immediate = true;
        self
    }

    /// Start a SQLite transaction with a plain `BEGIN` (Rails' deferred default): the write
    /// lock is taken at the first write, so overlapping transactions that only read do not
    /// wait for each other. Without it SQLite transactions are `BEGIN IMMEDIATE`. PostgreSQL
    /// has no such distinction, so it changes nothing there.
    #[must_use]
    pub const fn deferred(mut self) -> Self {
        self.deferred = true;
        self
    }

    /// `SET LOCAL lock_timeout` for this transaction (PostgreSQL; `Error::Unsupported`
    /// on SQLite). A statement that waits longer fails with `Error::LockTimeout`.
    #[must_use]
    pub const fn lock_timeout(mut self, d: Duration) -> Self {
        self.lock_timeout = Some(d);
        self
    }

    /// `SET LOCAL statement_timeout` for this transaction (PostgreSQL; `Error::Unsupported`
    /// on SQLite). A statement that runs longer fails with `Error::StatementTimeout`.
    #[must_use]
    pub const fn statement_timeout(mut self, d: Duration) -> Self {
        self.statement_timeout = Some(d);
        self
    }

    /// Run the block again, in a new transaction, when it fails with a retryable error.
    /// Only `transaction_with` honours it.
    #[must_use]
    pub const fn retry(mut self, policy: Retry) -> Self {
        self.retry = Some(policy);
        self
    }

    /// Send `BEGIN` now, and `SAVEPOINT` when a nested block opens (Rails
    /// `disable_lazy_transactions!`). The default of `begin` and `begin_with`.
    #[must_use]
    pub const fn eager(mut self) -> Self {
        self.lazy = Some(false);
        self
    }

    /// Send `BEGIN` with the first statement, and nothing at all for a block that runs none
    /// (Rails' lazy transactions). The default of `transaction` and `transaction_with`.
    #[must_use]
    pub const fn lazy(mut self) -> Self {
        self.lazy = Some(true);
        self
    }

    /// `with_lock` re-reads its row `FOR SHARE` in place of `FOR UPDATE` (Rails
    /// `record.with_lock("FOR SHARE")`): others may read it under the same lock, nobody may
    /// change it. Only `with_lock` honours it; SQLite has no row locks.
    #[must_use]
    pub const fn lock_for_share(mut self) -> Self {
        self.row_lock = Some(LockAst {
            strength: LockStrength::Share,
            wait: self.row_lock().wait,
        });
        self
    }

    /// `with_lock` fails at once with `Error::LockTimeout` when another transaction holds its
    /// row (`NOWAIT`, Rails `record.with_lock("FOR UPDATE NOWAIT")`). Only `with_lock` honours it;
    /// SQLite has no row locks.
    #[must_use]
    pub const fn lock_nowait(mut self) -> Self {
        self.row_lock = Some(LockAst {
            strength: self.row_lock().strength,
            wait: LockWait::Nowait,
        });
        self
    }

    /// The lock `with_lock` takes on its row.
    pub(crate) const fn row_lock(&self) -> LockAst {
        match self.row_lock {
            Some(lock) => lock,
            None => LockAst {
                strength: LockStrength::Update,
                wait: LockWait::Wait,
            },
        }
    }

    pub(crate) const fn retry_policy(&self) -> Option<Retry> {
        self.retry
    }

    /// Any option other than the isolation level and laziness.
    pub(crate) const fn has_session_options(&self) -> bool {
        self.read_only
            || self.deferrable
            || self.lock_timeout.is_some()
            || self.statement_timeout.is_some()
            || self.retry.is_some()
    }

    pub(crate) const fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub(crate) const fn is_joinable(&self) -> bool {
        !self.not_joinable
    }

    pub(crate) const fn requested_isolation(&self) -> Option<Isolation> {
        self.isolation
    }

    /// The `BEGIN` this transaction sends and what follows it, for `dialect`.
    /// `default` is the pool's default isolation, `lazy` the call's own default.
    pub(crate) fn plan(
        &self,
        dialect: Dialect,
        default: Option<Isolation>,
        lazy: bool,
        shared_cache: bool,
        read_uncommitted: bool,
    ) -> Result<BeginPlan> {
        let isolation = self.isolation.or(default);
        let lazy = self.lazy.unwrap_or(lazy);
        if dialect == Dialect::Sqlite {
            // Rails: only `:read_uncommitted`, and only on a shared-cache connection.
            let (setup, teardown) = match isolation {
                None => (Vec::new(), Vec::new()),
                Some(Isolation::ReadUncommitted) if shared_cache => (
                    vec!["PRAGMA read_uncommitted = 1".to_owned()],
                    vec![format!(
                        "PRAGMA read_uncommitted = {}",
                        u8::from(read_uncommitted)
                    )],
                ),
                Some(Isolation::ReadUncommitted) => {
                    return Err(Error::TransactionIsolation(
                        "You need to enable the shared-cache mode in SQLite mode before attempting to change the transaction isolation level",
                    ));
                }
                Some(_) => {
                    return Err(Error::TransactionIsolation(
                        "SQLite3 only supports the `read_uncommitted` transaction isolation level",
                    ));
                }
            };
            for (set, feature) in [
                (self.read_only, "read_only"),
                (self.deferrable, "deferrable"),
                (self.lock_timeout.is_some(), "lock_timeout"),
                (self.statement_timeout.is_some(), "statement_timeout"),
            ] {
                if set {
                    return Err(Error::Unsupported { feature, dialect });
                }
            }
            Ok(BeginPlan {
                // Rails: an isolated transaction is `BEGIN DEFERRED` (`begin_isolated_db_transaction`);
                // only the plain one is `BEGIN IMMEDIATE`.
                sql: if self.deferred || isolation.is_some() {
                    "BEGIN"
                } else {
                    "BEGIN IMMEDIATE"
                }
                .into(),
                setup,
                teardown,
                isolation,
                lazy,
            })
        } else {
            let mut sql = ControlText::from("BEGIN");
            if let Some(level) = isolation {
                sql += " ISOLATION LEVEL ";
                sql += level.sql();
            }
            if self.read_only {
                sql += " READ ONLY";
            }
            if self.deferrable {
                sql += " DEFERRABLE";
            }
            let mut setup = Vec::new();
            if let Some(d) = self.lock_timeout {
                setup.push(format!("SET LOCAL lock_timeout = '{}ms'", d.as_millis()));
            }
            if let Some(d) = self.statement_timeout {
                setup.push(format!(
                    "SET LOCAL statement_timeout = '{}ms'",
                    d.as_millis()
                ));
            }
            Ok(BeginPlan {
                sql,
                setup,
                teardown: Vec::new(),
                isolation,
                lazy,
            })
        }
    }
}

/// A transaction's `BEGIN` and the statements that follow it.
#[derive(Clone, Debug)]
pub struct BeginPlan {
    pub sql: ControlText,
    /// `SET LOCAL ..`, run right after the `BEGIN`.
    pub setup: Vec<String>,
    /// Run before the `COMMIT` or `ROLLBACK` (SQLite resets `read_uncommitted`, a connection setting).
    pub teardown: Vec<String>,
    pub isolation: Option<Isolation>,
    pub lazy: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pauses drawn at the same moment differ, or transactions that deadlocked together meet again.
    #[test]
    fn pauses_drawn_together_are_spread_over_the_whole_range() {
        let retry = Retry::times(10);
        let mut quarters = [0; 4];
        for _ in 0..64 {
            let pause = retry.pause(1);
            assert!(pause < Duration::from_millis(20));
            quarters[usize::try_from(pause.as_millis() / 5).unwrap()] += 1;
        }
        assert!(quarters.iter().all(|n| *n > 0), "{quarters:?}");
    }
}
