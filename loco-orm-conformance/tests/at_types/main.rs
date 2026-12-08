//! Conformance tests, unit AT (D254): the attribute-type files of Active Record
//! (`*_precision_test`, `date_time_test`, `boolean_test`, `binary_test`,
//! `numeric_data_test`, `types_test`, `type/*`). One module per Rails file, one test per
//! manifest row, named exactly after its id. See PORTING.md.
#![allow(non_snake_case)]

mod date_time_precision;
mod time_precision;
mod date_time;
mod boolean;
mod types;
mod type__date_time;
mod binary;
mod numeric_data;
