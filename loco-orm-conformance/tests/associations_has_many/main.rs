//! Conformance tests, area `associations` (PLAN §4.5), the `has_many` rows; split out of
//! `tests/associations` so each test binary builds in bounded memory: one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
#![allow(
    clippy::manual_assert,
    reason = "conformance tests fail by panic, not by assert"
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

/// `associations/has_many_associations_test.rb`: 321 manifest rows, 125 `port`.
mod associations__has_many_associations;
mod associations__has_many_h3;
mod associations__has_many_h4;
mod associations__has_many_hm;
mod associations__has_many_xp;
#[path = "../associations/common.rs"]
mod common;
mod company;
mod xd_has_many2;
