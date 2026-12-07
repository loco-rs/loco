//! Conformance tests, area `callbacks` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/callbacks/<module>.rs`) when porting its first test.
#![allow(non_snake_case)]

/// `callbacks_test.rb`: 21 manifest rows, 4 `port`.
mod callbacks;
mod rr;
/// `nested_attributes_with_callbacks_test.rb`: 10 manifest rows, 0 `port`.
mod nested_attributes_with_callbacks {}
/// `suppressor_test.rb`: 6 manifest rows, 0 `port`.
mod suppressor {}
/// `transaction_callbacks_test.rb`: 57 manifest rows, 21 `port`.
mod transaction_callbacks;
