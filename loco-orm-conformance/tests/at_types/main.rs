//! Conformance tests, unit AT (D254): the attribute-type files of Active Record
//! (`*_precision_test`, `date_time_test`, `boolean_test`, `binary_test`,
//! `numeric_data_test`, `types_test`, `type/*`). One module per Rails file, one test per
//! manifest row, named exactly after its id. See PORTING.md.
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

mod adapter_specific_registry;
mod binary;
mod boolean;
mod date_time;
mod numeric_data;
mod r04;
mod type__date_time;
mod type__integer;
mod type__string;
mod type__time;
mod type__unsigned_integer;
mod type_map;
mod type_registry;
mod types;
