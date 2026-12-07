//! Unit TO (D216): helpers of the transaction-option rows (`transaction_isolation_test.rb`,
//! the lazy-transaction rows of `transactions_test.rb`). The models are the existing `Tag`,
//! `Dog` and `Topic`; what the rows need is a recorder of the statements a pool sends and
//! the oracle's spelling of an isolation level (a Ruby symbol).
#![allow(missing_docs)]

use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::{Db, Isolation};
use serde_json::{json, Value};

use crate::ser::Ser;

/// `:read_committed`, `:repeatable_read`, ..: a level is a symbol in the trace.
impl Ser for Isolation {
    fn ser(&self) -> Value {
        let name = match self {
            Self::ReadUncommitted => "read_uncommitted",
            Self::ReadCommitted => "read_committed",
            Self::RepeatableRead => "repeatable_read",
            Self::Serializable => "serializable",
        };
        json!({ "__sym": name })
    }
}

/// The statements a pool sends from now on, transaction control included (Rails'
/// `ActiveSupport::Notifications.subscribed(.., "sql.active_record")`).
pub type Statements = Arc<Mutex<Vec<String>>>;

#[must_use]
pub fn record(db: &Db) -> Statements {
    let seen: Statements = Arc::default();
    let sink = Arc::clone(&seen);
    db.on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event.sql().trim().to_owned());
    });
    seen
}

/// `events.select { _1.match(/BEGIN ISOLATION LEVEL #{isolation}/) }.size`
/// (`assert_begin_isolation_level_event`).
#[must_use]
pub fn begins_with(seen: &Statements, isolation: &str) -> usize {
    let needle = format!("BEGIN ISOLATION LEVEL {isolation}");
    seen.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|sql| sql.contains(&needle))
        .count()
}

/// The first word of every statement, in order: the shape of `capture_sql` that the
/// lazy-transaction rows compare (`/BEGIN/i`, `/DELETE/i`, `/^SAVEPOINT/i`, ..).
#[must_use]
pub fn words(seen: &Statements) -> Vec<String> {
    seen.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|sql| {
            sql.split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_uppercase()
        })
        .collect()
}

/// Forget what was recorded.
pub fn clear(seen: &Statements) {
    seen.lock().unwrap_or_else(PoisonError::into_inner).clear();
}
