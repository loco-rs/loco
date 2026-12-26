//! Conformance tests, area `associations` (PLAN §4.5), the `has_many` :through and nested :through rows; split out of
//! `tests/associations` so each test binary builds in bounded memory: one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
#![allow(
    clippy::manual_assert,
    reason = "conformance tests fail by panic, not by assert"
)]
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
#![recursion_limit = "512"]

/// `associations/has_many_through_associations_test.rb`: 172 manifest rows, 48 `port`.
mod associations__has_many_through_associations;
/// `associations/has_many_through_disable_joins_associations_test.rb`: 29 manifest rows, 0 `port`.
mod associations__has_many_through_disable_joins_associations;
/// `associations/nested_through_associations_test.rb`: 64 manifest rows, 44 `port`.
mod associations__nested_through_associations;
mod associations_ht;
mod associations_t4;
#[path = "../associations/common.rs"]
mod common;
mod hmt_xn;
