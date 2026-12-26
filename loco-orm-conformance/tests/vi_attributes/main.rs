//! Unit VI (D266): the rows of `attributes_test.rb` that need the attribute API
//! (`Attr<T: AttributeType>`, `#[column(initial = f)]`, virtual attributes with a default).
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

mod attributes;
mod xe_children;
mod xq_inspect;
