//! Conformance tests, area `transactions` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/transactions/<module>.rs`) when porting its first test.
#![recursion_limit = "512"]
#![allow(
    clippy::items_after_statements,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::float_cmp,
    reason = "test code"
)]
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::useless_conversion,
    clippy::await_holding_lock,
    clippy::type_complexity,
    reason = "a test is named after its Rails test, and a port keeps the statements of that test"
)]

mod au_gaps;
/// `transaction_instrumentation_test.rb`: 21 manifest rows, 0 `port`.
mod dy;
mod hc;
/// Behaviour that no Rails test covers, with expected values written by hand.
#[path = "../../../loco-orm/tests/own/transactions/mod.rs"]
mod own;
/// D620: R09 rows with a typed counterpart (state after rollback).
mod r09;
/// D3017: R17 rows observing state after a rollback.
mod r17;
/// D624: R07 (thread) rows with a typed counterpart.
mod th;
mod transaction_instrumentation;
/// `transaction_isolation_test.rb`: 26 manifest rows, 8 `port`.
mod transaction_isolation;
/// `transactions_test.rb`: 100 manifest rows, 28 `port`.
mod transactions;
/// Rows D212 re-triaged to `port` + `known_gap`.
mod up;
mod xq_commit;
mod xq_isolation;
mod xq_uuid;
