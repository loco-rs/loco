//! Conformance tests, area `callbacks` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/callbacks/<module>.rs`) when porting its first test.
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

/// `callbacks_test.rb`: 21 manifest rows, 4 `port`.
mod callbacks;
/// `nested_attributes_with_callbacks_test.rb`: 10 manifest rows, 0 `port`.
mod nested_attributes_with_callbacks;
mod rr;
/// `suppressor_test.rb`: 6 manifest rows, 0 `port`.
mod suppressor {}
/// `transaction_callbacks_test.rb`: 57 manifest rows, 21 `port`.
mod transaction_callbacks;
mod transaction_callbacks_dynamic;
