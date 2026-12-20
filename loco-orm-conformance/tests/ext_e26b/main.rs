//! Ports of `na`-classified rows in validations, query methods and enums that loco-orm
//! can express (task e26b). One module per Rails file; see `PORTING.md`.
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

mod batches_e26b;
mod calculations_e26b;
mod relation_e26b;
