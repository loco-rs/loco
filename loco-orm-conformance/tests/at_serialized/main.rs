//! Conformance tests, unit AT (D254): `serialized_attribute_test.rb`. See PORTING.md.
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
    clippy::type_complexity
)]

mod models;
mod serialized_attribute;
