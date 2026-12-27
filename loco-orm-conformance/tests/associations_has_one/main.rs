//! Conformance tests, area `associations` (PLAN §4.5), the `has_one`, `has_one` :through, `inverse_of` and `delegated_type` rows; split out of
//! `tests/associations` so each test binary builds in bounded memory: one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
#![allow(
    clippy::manual_assert,
    reason = "conformance tests fail by panic, not by assert"
)]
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
#![recursion_limit = "512"]

/// `associations/has_one_associations_test.rb`: 105 manifest rows, 23 `port`.
mod associations__has_one_associations;
/// `associations/has_one_through_associations_test.rb`: 52 manifest rows, 13 `port`.
mod associations__has_one_through_associations;
/// `associations/has_one_through_disable_joins_associations_test.rb`: 5 manifest rows, 0 `port`.
mod associations__has_one_through_disable_joins_associations;
/// `associations/inverse_associations_test.rb`; the rows about one shared object are in `inverse_values`.
mod associations__inverse_associations;
mod associations_dt;
#[path = "../associations/common.rs"]
mod common;
/// `delegated_type_test.rb` (unit DT, D235).
mod delegated_type;
mod has_one_g2;
mod has_one_xn;
mod inverse_values;
mod inverse_xi;
mod inverse_xl;
mod xq_inverse_load;

/// The assertions after a change of one Ruby object read through another (`human.name = "Bongo"`, then `face.human.name`).
/// `tests/ui/associations__inverse_associations__*` shows that such a change does not compile (D110, D4312).
#[track_caller]
fn not_shared(keys: &[&str]) {
    for key in keys {
        loco_orm_conformance::oracle::unchecked(
            key,
            &["assert_equal"],
            "two associations hold two values: a change of one is not a change of the other",
        );
    }
}
