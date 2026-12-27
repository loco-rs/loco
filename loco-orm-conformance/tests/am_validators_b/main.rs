//! Conformance tests, area `activemodel` (`activemodel/test/cases`), group `am_validators_b`: one module per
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

/// `validations/callbacks_test.rb`: 16 manifest rows.
mod am__validations__callbacks;
/// `validations/conditional_validation_test.rb`: 14 manifest rows.
mod am__validations__conditional_validation;
/// `validations/confirmation_validation_test.rb`: 9 manifest rows.
mod am__validations__confirmation_validation;
/// `validations/exclusion_validation_test.rb`: 11 manifest rows.
mod am__validations__exclusion_validation;
/// `validations/format_validation_test.rb`: 16 manifest rows.
mod am__validations__format_validation;
/// `validations/i18n_generate_message_validation_test.rb`: 32 manifest rows.
mod am__validations__i18n_generate_message_validation;
/// `validations/i18n_validation_test.rb`: 36 manifest rows.
mod am__validations__i18n_validation;
/// `validations/inclusion_validation_test.rb`: 15 manifest rows.
mod am__validations__inclusion_validation;
/// `validations/validates_test.rb`: 21 manifest rows.
mod am__validations__validates;
/// `validations/validations_context_test.rb`: 5 manifest rows.
mod am__validations__validations_context;
/// `validations/with_validation_test.rb`: 15 manifest rows.
mod am__validations__with_validation;
