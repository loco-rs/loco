//! Conformance tests, area `validations` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/validations/<module>.rs`) when porting its first test.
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

mod dy;
/// `validations_test.rb`: 21 manifest rows, 12 `port`.
mod rr;
mod validations;
/// `validations/absence_validation_test.rb`: 5 manifest rows, 1 `port`.
mod validations__absence_validation;
/// `validations/association_validation_test.rb`: 10 manifest rows, 1 `port`.
mod validations__association_validation;
/// `validations/i18n_generate_message_validation_test.rb`: 11 manifest rows, 0 `port`.
mod validations__i18n_generate_message_validation;
/// `validations/i18n_validation_test.rb`: 4 manifest rows, 0 `port`.
mod validations__i18n_validation;
/// `validations/length_validation_test.rb`: 5 manifest rows, 0 `port`.
mod validations__length_validation;
/// `validations/numericality_validation_test.rb`: 14 manifest rows, 1 `port`.
mod validations__numericality_validation;
/// `validations/presence_validation_test.rb`: 8 manifest rows, 2 `port`.
mod validations__presence_validation;
/// `validations/uniqueness_validation_test.rb`: 55 manifest rows, 30 `port`.
mod validations__uniqueness_validation;
mod validations_au_gaps;
mod xb_acceptance;
