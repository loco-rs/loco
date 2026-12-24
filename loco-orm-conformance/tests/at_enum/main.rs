//! `enum_test.rb` (unit AT, D254): Rails `enum` declarations as `#[db_enum]` columns.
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

mod enum_r17;
mod enum_test;
mod enum_xl;
mod models;
mod r04;
