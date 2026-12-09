//! Conformance tests, area `transactions` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/transactions/<module>.rs`) when porting its first test.
#![allow(non_snake_case)]

mod au_gaps;
/// `transaction_instrumentation_test.rb`: 21 manifest rows, 0 `port`.
mod dy;
mod hc;
/// D620: R09 rows with a typed counterpart (state after rollback).
mod r09;
/// D624: R07 (thread) rows with a typed counterpart.
mod th;
mod transaction_instrumentation;
/// `transaction_isolation_test.rb`: 26 manifest rows, 8 `port`.
mod transaction_isolation;
/// `transactions_test.rb`: 100 manifest rows, 28 `port`.
mod transactions;
/// Rows D212 re-triaged to `port` + `known_gap`.
mod up;
