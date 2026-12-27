//! Unit TO (D216): helpers of the transaction-option rows (`transaction_isolation_test.rb`,
//! the lazy-transaction rows of `transactions_test.rb`). The models are the existing `Tag`,
//! `Dog` and `Topic`; what the rows need is a recorder of the statements a pool sends and
//! the oracle's spelling of an isolation level (a Ruby symbol).
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::Db;

// D268: the `Ser` impl for a loco_orm type moved to `src/ser_foreign.rs` (orphan rule: only the core crate may write it).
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
