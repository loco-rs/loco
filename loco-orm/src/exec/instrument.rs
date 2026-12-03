//! Statement instrumentation (SPEC §7.8, D73): every statement an executor sends is
//! reported to the hooks registered on its `Db`, with its binds, timing and outcome.

use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use crate::ast::Statement;
use crate::error::{Dialect, Error, Result};
use crate::types::Value;

type Hook = Arc<dyn Fn(&StatementEvent<'_>) + Send + Sync>;

/// The hooks of one `Db`, shared by every executor it hands out.
#[derive(Default)]
pub struct Hooks {
    list: RwLock<Vec<Hook>>,
}

impl Hooks {
    pub fn add(&self, hook: Hook) {
        match self.list.write() {
            Ok(mut list) => list.push(hook),
            Err(poisoned) => poisoned.into_inner().push(hook),
        }
    }

    fn snapshot(&self) -> Vec<Hook> {
        match self.list.read() {
            Ok(list) => list.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    fn active(&self) -> bool {
        match self.list.read() {
            Ok(list) => !list.is_empty(),
            Err(poisoned) => !poisoned.into_inner().is_empty(),
        }
    }

    /// Start timing `statement`; `None` when nothing listens (the fast path) or a
    /// bind cannot be encoded (the driver refuses the statement before sending it).
    pub fn start(self: &Arc<Self>, statement: &Statement, dialect: Dialect) -> Option<Pending> {
        if !self.active() {
            return None;
        }
        let binds = statement
            .binds
            .iter()
            .map(crate::types::Bind::to_value)
            .collect::<Option<Vec<_>>>()?;
        Some(Pending {
            hooks: Arc::clone(self),
            sql: statement.sql.clone(),
            binds,
            dialect,
            started: Instant::now(),
        })
    }

    /// Start timing a transaction-control statement the driver sends itself
    /// (`BEGIN`, `COMMIT`, `ROLLBACK`).
    pub fn start_control(self: &Arc<Self>, sql: &str, dialect: Dialect) -> Option<Pending> {
        if !self.active() {
            return None;
        }
        Some(Pending {
            hooks: Arc::clone(self),
            sql: sql.to_owned(),
            binds: Vec::new(),
            dialect,
            started: Instant::now(),
        })
    }
}

/// A statement in flight.
pub struct Pending {
    hooks: Arc<Hooks>,
    sql: String,
    binds: Vec<Value>,
    dialect: Dialect,
    started: Instant,
}

impl Pending {
    fn emit(&self, outcome: Outcome<'_>) {
        let event = StatementEvent {
            sql: &self.sql,
            binds: &self.binds,
            dialect: self.dialect,
            elapsed: self.started.elapsed(),
            outcome,
        };
        for hook in self.hooks.snapshot() {
            hook(&event);
        }
    }

    pub fn fetched<T>(self, result: &Result<Vec<T>>) {
        self.emit(match result {
            Ok(rows) => Outcome::Returned(u64::try_from(rows.len()).unwrap_or(u64::MAX)),
            Err(error) => Outcome::Failed(error),
        });
    }

    pub fn executed(self, result: &Result<u64>) {
        self.emit(match result {
            Ok(n) => Outcome::Affected(*n),
            Err(error) => Outcome::Failed(error),
        });
    }

    pub fn finished(self, result: &Result<()>) {
        self.emit(match result {
            Ok(()) => Outcome::Done,
            Err(error) => Outcome::Failed(error),
        });
    }
}

/// Report the outcome of `pending`, if any, and hand `result` back.
pub fn fetched<T>(pending: Option<Pending>, result: Result<Vec<T>>) -> Result<Vec<T>> {
    if let Some(p) = pending {
        p.fetched(&result);
    }
    result
}

/// Report the outcome of `pending`, if any, and hand `result` back.
pub fn executed(pending: Option<Pending>, result: Result<u64>) -> Result<u64> {
    if let Some(p) = pending {
        p.executed(&result);
    }
    result
}

/// Report the outcome of `pending`, if any, and hand `result` back.
pub fn finished(pending: Option<Pending>, result: Result<()>) -> Result<()> {
    if let Some(p) = pending {
        p.finished(&result);
    }
    result
}

/// Report a `BEGIN`, if traced, and hand the opened transaction back.
pub fn opened<T>(pending: Option<Pending>, result: Result<T>) -> Result<T> {
    if let Some(p) = pending {
        p.emit(match &result {
            Ok(_) => Outcome::Done,
            Err(error) => Outcome::Failed(error),
        });
    }
    result
}

#[derive(Clone, Copy, Debug)]
enum Outcome<'a> {
    Returned(u64),
    Affected(u64),
    /// Transaction control: no rows either way.
    Done,
    Failed(&'a Error),
}

/// One statement the ORM sent, reported to the hooks of [`Db::on_statement`]
/// after it finished.
///
/// [`Db::on_statement`]: crate::exec::Db::on_statement
#[derive(Debug)]
pub struct StatementEvent<'a> {
    sql: &'a str,
    binds: &'a [Value],
    dialect: Dialect,
    elapsed: Duration,
    outcome: Outcome<'a>,
}

impl StatementEvent<'_> {
    /// The SQL text, with the dialect's placeholders (`?` or `$n`).
    #[must_use]
    pub const fn sql(&self) -> &str {
        self.sql
    }

    /// The bound values, one per placeholder, in order.
    #[must_use]
    pub const fn binds(&self) -> &[Value] {
        self.binds
    }

    /// The dialect it ran on.
    #[must_use]
    pub const fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// How long the statement took, from just before it was sent until its result
    /// (every row, for a read) arrived.
    #[must_use]
    pub const fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// The rows a read returned; `None` for a statement run for its effect, or one
    /// that failed.
    #[must_use]
    pub const fn rows_returned(&self) -> Option<u64> {
        match self.outcome {
            Outcome::Returned(n) => Some(n),
            _ => None,
        }
    }

    /// The rows a write changed, as the database counts them; `None` for a read or
    /// a failed statement.
    #[must_use]
    pub const fn rows_affected(&self) -> Option<u64> {
        match self.outcome {
            Outcome::Affected(n) => Some(n),
            _ => None,
        }
    }

    /// The error the statement failed with.
    #[must_use]
    pub const fn error(&self) -> Option<&Error> {
        match self.outcome {
            Outcome::Failed(error) => Some(error),
            _ => None,
        }
    }

    /// True for `BEGIN`, `COMMIT`, `ROLLBACK`, `SAVEPOINT`, `RELEASE SAVEPOINT` and
    /// `ROLLBACK TO SAVEPOINT`.
    #[must_use]
    pub fn is_transaction_control(&self) -> bool {
        let first = self.sql.split_whitespace().next().unwrap_or("");
        ["BEGIN", "COMMIT", "ROLLBACK", "SAVEPOINT", "RELEASE", "END"]
            .iter()
            .any(|k| first.eq_ignore_ascii_case(k))
    }
}
