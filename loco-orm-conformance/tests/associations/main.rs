//! Conformance tests, area `associations` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/associations/<module>.rs`) when porting its first test.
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

mod common;
mod rr;

/// `associations_test.rb`: 136 manifest rows, 32 `port`.
mod associations;
mod associations__bidirectional_destroy_dependencies;
/// `associations/callbacks_test.rb`: 18 manifest rows, 0 `port`.
mod associations__callbacks;
/// `associations/deprecation_test.rb`: 21 manifest rows, 0 `port`.
mod associations__deprecation;
mod associations__misc_xp;
mod associations__sti_build;
mod associations__sx_unsaved;
mod associations_a6;
mod associations_a6_gaps;
mod associations_au_gaps;
mod associations_aw;
mod associations_ds;
mod associations_h3;
mod associations_va_gaps;
mod associations_y1;
mod kq;
/// `associations/bidirectional_destroy_dependencies_test.rb`: 3 manifest rows, 2 `port`.
mod xb_target;
/// `associations/eager_load_includes_full_sti_class_test.rb`: 8 manifest rows, 0 `port`.
/// `associations/extension_test.rb`: 12 manifest rows, 0 `port`.
mod associations__extension {}
/// `associations/inner_join_association_test.rb`: 31 manifest rows, 15 `port`.
mod associations__inner_join_association;
/// `associations/left_outer_join_association_test.rb`: 19 manifest rows, 9 `port`.
mod associations__left_outer_join_association;
/// `associations/nested_error_test.rb`: 4 manifest rows, 0 `port`.
mod associations__nested_error {}
mod a3_gaps;
mod activejob__destroy_association_async;
/// `associations/required_test.rb`: 7 manifest rows, 2 `port`.
mod associations__required;
/// `habtm_destroy_order_test.rb`: 4 manifest rows, 0 `port`.
mod habtm_destroy_order {}
/// Rows D212 re-triaged to `port` + `known_gap`.
mod up;
