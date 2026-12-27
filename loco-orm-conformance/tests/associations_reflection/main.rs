//! Conformance tests, area `associations` (PLAN §4.5), the reflection rows; split out of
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

mod associations_hb;
mod associations_hb_gaps;
mod associations_hc;
#[path = "../associations/common.rs"]
mod common;
/// `reflection_test.rb`: 77 manifest rows, 3 `port`.
mod reflection;
/// `reflection_test.rb`, the schema-reflection rows (unit S2, D120).
mod schema_reflection;
mod xc_reflection;
