//! Conformance tests, area `querying` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/querying/<module>.rs`) when porting its first test.
#![recursion_limit = "512"]
#![allow(
    clippy::manual_assert,
    reason = "conformance tests fail by panic, not by assert"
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
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::items_after_statements,
    clippy::float_cmp,
    reason = "test code"
)]

mod finder_zone;
mod hb;
/// Behaviour no ported test covers; it lives with loco-orm's own tests.
#[path = "../../../loco-orm/tests/own/querying/mod.rs"]
mod own;
mod rr;
mod s2_gaps;

/// `annotate_test.rb`: 2 manifest rows, 2 `port`.
mod annotate;
/// `asynchronous_queries_test.rb`: 11 manifest rows, 0 `port`.
mod asynchronous_queries {}
/// `batches_test.rb`: 110 manifest rows, 27 `port`.
mod batches;
mod batches_bx;
mod batches_g2;
/// `bind_parameter_test.rb`: 17 manifest rows, 2 `port`.
mod bind_parameter;
mod bind_parameter_st;
mod bx_from;
/// `calculations_test.rb`: 236 manifest rows, 168 `port`.
mod calculations;
mod calculations_c3;
mod calculations_fc;
mod calculations_in;
mod calculations_q4;
mod calculations_q5;
mod calculations_sr;
mod calculations_tz;
mod calculations_xp;
mod finder_ep;
mod finder_fc;
mod finder_qr;
mod xc_misc;
/// `column_alias_test.rb`: 1 manifest rows, 0 `port`.
mod column_alias {}
/// `explain_test.rb`: 14 manifest rows, 11 `port`.
mod explain;
/// `explain_subscriber_test.rb`: 8 manifest rows, 0 `port`.
mod explain_subscriber;
/// `finder_test.rb`: 278 manifest rows, 166 `port`.
mod finder;
mod finder_q3;
mod finder_q4;
mod finder_q5;
mod finder_q6;
mod finder_sr;
mod finder_st;
mod finder_xp;
mod q3_gaps;
mod xb_strong;
mod xb_unprepared;
/// `finder_respond_to_test.rb`: 9 manifest rows, 0 `port`.
mod finder_respond_to {}
mod dy;
/// `query_cache_test.rb`: 67 manifest rows, 0 `port`.
mod query_cache;
/// `query_logs_test.rb`: 25 manifest rows, 19 `port`.
mod query_logs;
/// `relation/delegation_test.rb`: 4 manifest rows, 0 `port`.
mod relation__delegation {}
/// `relation/predicate_builder_test.rb`: 6 manifest rows, 0 `port`.
mod relation__predicate_builder {}
mod misc_xp;
/// `relation/where_clause_test.rb`: 22 manifest rows, 0 `port`.
mod relation__where_clause {}
mod joins_xc;
mod unsafe_raw_sql_xc;
mod where_clause_xp;
/// `result_test.rb`: 15 manifest rows, 0 `port`.
mod result {}
/// `sanitize_test.rb`: 22 manifest rows, 1 `port`.
mod sanitize;
/// `statement_cache_test.rb`: 13 manifest rows, 2 `port`.
mod statement_cache {}
mod ql;
/// `table_metadata_test.rb`: 1 manifest rows, 0 `port`.
mod table_metadata {}
/// `unsafe_raw_sql_test.rb`: 37 manifest rows, 10 `port`.
mod unsafe_raw_sql;
/// Rows D212 re-triaged to `port` + `known_gap`.
mod up;
mod xq_batches;
