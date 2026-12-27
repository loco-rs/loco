//! Conformance tests, area `activemodel` (`activemodel/test/cases`), group `am_attributes`: one module per
//! Rails test file, one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! Every file of the group is declared here already.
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

/// `attribute_test.rb`: 33 manifest rows.
mod am__attribute;
/// `attribute_assignment_test.rb`: 12 manifest rows.
mod am__attribute_assignment;
/// `attribute_methods_test.rb`: 24 manifest rows.
mod am__attribute_methods;
/// `attribute_registration_test.rb`: 23 manifest rows.
mod am__attribute_registration;
/// `attribute_set_test.rb`: 30 manifest rows.
mod am__attribute_set;
/// `attributes_test.rb`: 13 manifest rows.
mod am__attributes;
/// `attributes/normalization_test.rb`: 12 manifest rows.
mod am__attributes__normalization;
/// `attributes_dirty_test.rb`: 20 manifest rows.
mod am__attributes_dirty;
/// `callbacks_test.rb`: 11 manifest rows.
mod am__callbacks;
/// `dirty_test.rb`: 25 manifest rows.
mod am__dirty;
/// `forbidden_attributes_protection_test.rb`: 3 manifest rows.
mod am__forbidden_attributes_protection;
