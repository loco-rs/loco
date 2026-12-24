//! Conformance tests, area `activemodel` (`activemodel/test/cases`), group `am_validators_a`: one module per
//! Rails test file, one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! Every file of the group is declared here already.
#![allow(
    clippy::redundant_closure,
    reason = "a Ruby lambda is ported as a closure, a method name as a function"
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

/// `validations_test.rb`: 45 manifest rows.
mod am__validations;
/// `validations/absence_validation_test.rb`: 5 manifest rows.
mod am__validations__absence_validation;
/// `validations/acceptance_validation_test.rb`: 10 manifest rows.
mod am__validations__acceptance_validation;
/// `validations/comparison_validation_test.rb`: 33 manifest rows.
mod am__validations__comparison_validation;
/// `validations/length_validation_test.rb`: 41 manifest rows.
mod am__validations__length_validation;
/// `validations/numericality_validation_test.rb`: 41 manifest rows.
mod am__validations__numericality_validation;
/// `validations/presence_validation_test.rb`: 7 manifest rows.
mod am__validations__presence_validation;
