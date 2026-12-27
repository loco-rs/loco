//! Conformance tests, area `associations` (PLAN §4.5), the preloader and cascaded eager loading rows; split out of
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

mod associations__cascaded_eager_loading;
mod associations__eager_load_includes_full_sti_class;
/// `associations/eager_load_nested_include_test.rb`: 2 manifest rows, 2 `port`.
mod associations__eager_load_nested_include;
/// `associations/eager_singularization_test.rb`: 6 manifest rows, 5 `port`.
mod associations__eager_singularization;
mod associations_as;
mod associations_ep;
mod associations_pl;
#[path = "../associations/common.rs"]
mod common;
