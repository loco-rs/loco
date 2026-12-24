//! Conformance tests, unit AT (D254): `aggregations_test.rb`. `attributes_test.rb` is VI's (D266),
//! `multiparameter_attributes_test.rb` is XC (D2214). See PORTING.md.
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

mod aggregations;
mod multiparameter;
mod xq_value_equality;
