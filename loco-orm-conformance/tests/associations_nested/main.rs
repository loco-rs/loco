//! Conformance tests, area `associations` (PLAN §4.5), the nested attributes rows; split out of
//! `tests/associations` so each test binary builds in bounded memory: one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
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

mod a5_nested;
#[path = "../associations/common.rs"]
mod common;
/// `nested_attributes_test.rb`: 130 manifest rows, 0 `port`.
mod nested_attributes;
mod xf_nested;
mod xf_strkey;
