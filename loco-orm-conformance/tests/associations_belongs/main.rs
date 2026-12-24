//! Conformance tests, area `associations` (PLAN §4.5), the `belongs_to`, habtm, autosave, nested attributes and counter-cache rows; split out of
//! `tests/associations` so each test binary builds in bounded memory: one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/associations_belongs/<module>.rs`) when porting its first test.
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

/// `associations/belongs_to_associations_test.rb`: 177 manifest rows, 73 `port`.
mod associations__belongs_to_associations;
mod associations__belongs_to_required;
mod b2;
#[path = "../associations/common.rs"]
mod common;
/// `counter_cache_test.rb`: 58 manifest rows, 22 `port`.
mod counter_cache;
mod deprecated_z1;
mod dy;
mod xd_belongs;
mod xd_counter_cache;
mod xd_has_many;
