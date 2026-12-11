//! Conformance tests, area `associations` (PLAN §4.5), the eager loading, has_many, has_many :through and join-model rows; split out of
//! `tests/associations` so each test binary builds in bounded memory: one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/associations_eager/<module>.rs`) when porting its first test.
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

mod associations__cascaded_eager_loading;
/// `associations/eager_test.rb`: 199 manifest rows, 132 `port`.
mod associations__eager;
/// `associations/eager_load_nested_include_test.rb`: 2 manifest rows, 2 `port`.
mod associations__eager_load_nested_include;
/// `associations/eager_singularization_test.rb`: 6 manifest rows, 5 `port`.
mod associations__eager_singularization;
mod associations__eager_xc;
mod associations__eager_xp;
/// `associations/has_many_associations_test.rb`: 321 manifest rows, 125 `port`.
mod associations__has_many_associations;
mod associations__has_many_h3;
mod associations__has_many_h4;
mod associations__has_many_hm;
/// `associations/has_many_through_associations_test.rb`: 172 manifest rows, 48 `port`.
mod associations__has_many_through_associations;
/// `associations/has_many_through_disable_joins_associations_test.rb`: 29 manifest rows, 0 `port`.
mod associations__has_many_through_disable_joins_associations;
mod associations__has_many_xp;
/// `associations/join_model_test.rb`: 102 manifest rows, 57 `port`.
mod associations__join_model;
/// `associations/nested_through_associations_test.rb`: 64 manifest rows, 44 `port`.
mod associations__nested_through_associations;
#[path = "../associations/common.rs"]
mod common;
/// `strict_loading_test.rb`: 57 manifest rows, 6 `port`.
mod ea;
mod hmt_xn;
mod strict_loading;
mod xb_eager;
/// `associations/cascaded_eager_loading_test.rb`: 27 manifest rows, 20 `port`.
mod xc_assoc;
mod xd_has_many2;
