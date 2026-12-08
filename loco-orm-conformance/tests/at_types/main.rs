//! Conformance tests, unit AT (D254): the attribute-type files of Active Record
//! (`*_precision_test`, `date_time_test`, `boolean_test`, `binary_test`,
//! `numeric_data_test`, `types_test`, `type/*`). One module per Rails file, one test per
//! manifest row, named exactly after its id. See PORTING.md.
#![allow(non_snake_case)]

mod binary;
mod boolean;
mod date_time;
mod date_time_precision;
mod numeric_data;
mod time_precision;
mod type__date_time;
mod types;
