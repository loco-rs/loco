//! Conformance tests, area `associations` (PLAN §4.5), the belongs_to, habtm, autosave, nested attributes and counter-cache rows; split out of
//! `tests/associations` so each test binary builds in bounded memory: one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/associations_belongs/<module>.rs`) when porting its first test.
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::useless_conversion,
    clippy::await_holding_lock,
    clippy::type_complexity
)]
#![recursion_limit = "512"]

mod a5;
mod a5_gaps;
mod a5_nested;
mod ab;
/// `associations/belongs_to_associations_test.rb`: 177 manifest rows, 73 `port`.
mod associations__belongs_to_associations;
mod associations__belongs_to_required;
/// `associations/has_and_belongs_to_many_associations_test.rb`: 96 manifest rows, 34 `port`.
mod associations__has_and_belongs_to_many_associations;
mod associations_h3_gaps;
mod associations_ht;
/// `autosave_association_test.rb`: 183 manifest rows, 2 `port`.
mod autosave_association;
mod autosave_i3;
mod b2;
#[path = "../associations/common.rs"]
mod common;
/// `counter_cache_test.rb`: 58 manifest rows, 22 `port`.
mod counter_cache;
mod deprecated_z1;
mod dy;
mod habtm_xn;
/// `nested_attributes_test.rb`: 130 manifest rows, 0 `port`.
mod nested_attributes;
mod xd_belongs;
mod xd_counter_cache;
mod xd_has_many;
mod xf_autosave;
mod xf_habtm;
mod xf_nested;
mod xf_strkey;
mod xq_autosave;
