//! Conformance tests, area `associations` (PLAN §4.5), the eager loading, `has_many`, `has_many` :through and join-model rows; split out of
//! `tests/associations` so each test binary builds in bounded memory: one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/associations_eager/<module>.rs`) when porting its first test.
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

/// `associations/eager_test.rb`: 199 manifest rows, 132 `port`.
mod associations__eager;
mod associations__eager_xc;
mod associations__eager_xp;
#[path = "../associations/common.rs"]
mod common;
/// `strict_loading_test.rb`: 57 manifest rows, 6 `port`.
mod ea;
mod strict_loading;
/// `associations/cascaded_eager_loading_test.rb`: 27 manifest rows, 20 `port`.
mod xc_assoc;
