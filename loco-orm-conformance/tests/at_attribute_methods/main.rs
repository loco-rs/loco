//! Unit AT (D254): `attribute_methods_test.rb` and `attribute_methods/time_zone_converter_test.rb`
//! (the two rows of `attribute_methods/read_test.rb` are na). One module per Rails file; the
//! rows triaged to a known gap are in `gaps`.
#![allow(
    clippy::items_after_statements,
    clippy::manual_assert,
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

mod attribute_methods;
mod models;
mod overrides;
mod predicates;
mod r04;
mod time_zone_converter;
mod xe_alias;
mod xe_dispatch;
mod xg_attributes;
mod xq_attribute_for_inspect;
mod zone;
