//! Conformance tests, area `adapters` (D3004): one module per Rails adapter test file, one test
//! per manifest row, named exactly after its id. See PORTING.md.
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::useless_conversion,
    clippy::await_holding_lock,
    clippy::type_complexity
)]

mod sqlite3_quoting;
mod postgresql_enum;
mod postgresql_postgresql_adapter;
mod postgresql_uuid;
mod postgresql_array;
mod postgresql_timestamp;
