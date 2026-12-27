//! Unit VI (D266): the rows of `date_time_precision_test.rb` and `time_precision_test.rb` that
//! need a per-column precision on the model field (`#[column(precision = n)]`) and the
//! builder's range check. `create_table` + `add_column` is migration steps on a scratch
//! database (`Mig`); the model reads and writes that table through `m.db()`.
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

mod common;
mod date_time_precision;
mod time_precision;
