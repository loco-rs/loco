//! Conformance tests, area `serialization` (D255): one module per batch file, one test per manifest row,
//! named exactly after its id. See PORTING.md.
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

mod serialization;
mod wire;
mod yaml_serialization;
