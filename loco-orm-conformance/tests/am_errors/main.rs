//! Conformance tests, area `activemodel` (`activemodel/test/cases`), group `am_errors`: one module per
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

/// `access_test.rb`: 4 manifest rows.
mod am__access;
/// `api_test.rb`: 7 manifest rows.
mod am__api;
/// `conversion_test.rb`: 14 manifest rows.
mod am__conversion;
/// `error_test.rb`: 28 manifest rows.
mod am__error;
/// `errors_test.rb`: 87 manifest rows.
mod am__errors;
/// `lint_test.rb`: no manifest rows (see `manifest/files-without-tests.toml`).
mod am__lint;
/// `model_test.rb`: 8 manifest rows.
mod am__model;
/// `naming_test.rb`: 58 manifest rows.
mod am__naming;
/// `nested_error_test.rb`: 4 manifest rows.
mod am__nested_error;
/// `railtie_test.rb`: 5 manifest rows.
mod am__railtie;
/// `translation_test.rb`: 26 manifest rows.
mod am__translation;
/// Values in the recorded shapes.
mod support;
