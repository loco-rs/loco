//! Conformance tests, area `persistence` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/persistence/<module>.rs`) when porting its first test.
#![allow(
    clippy::manual_assert,
    reason = "conformance tests fail by panic, not by assert"
)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::items_after_statements,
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

mod dy;
mod ea;
mod fcp;
mod hb_gaps;
mod insert_all_names;
mod p3b;
mod persistence_xp;
mod r04;
mod rr;
mod sg;
mod xd_inheritance;
mod xg_virtual;

/// `clone_test.rb`: 4 manifest rows, 0 `port`.
mod clone {}
/// `custom_locking_test.rb`: 1 manifest rows, 0 `port`.
mod custom_locking {}
/// `defaults_test.rb`: 25 manifest rows, 2 `port`.
mod defaults;
/// `dirty_test.rb`: 62 manifest rows, 4 `port`.
mod dirty;
/// `dup_test.rb`: 19 manifest rows, 0 `port`.
mod dup;
/// `inheritance_test.rb`: 74 manifest rows (D116).
mod inheritance;
/// `inheritance_test.rb`, the rows D116 deferred (D165).
mod inheritance_i2;
mod inheritance_xb;
mod inheritance_xi;
/// `insert_all_test.rb`: 93 manifest rows, 38 `port`.
mod insert_all;
mod insert_all_i3;
/// `insert_all_test.rb`, D761: bulk writes through a has-many proxy.
mod insert_all_in;
mod insert_all_q3;
mod insert_all_up;
mod insert_all_xl;
/// `locking_test.rb`: 69 manifest rows, 40 `port`.
mod locking;
mod normalize_once;
mod xb_becomes;
mod xb_partial_insert;
mod xb_readonly;
/// `normalized_attribute_test.rb`: 7 manifest rows, 0 `port`.
mod normalized_attribute {}
/// `persistence_test.rb`: 174 manifest rows, 98 `port`.
mod persistence;
/// `persistence/reload_association_cache_test.rb`: 1 manifest rows, 0 `port`.
mod persistence__reload_association_cache;
/// `primary_keys_test.rb`: 61 manifest rows, 23 `port`.
mod primary_keys;
mod primary_keys_pk;
/// `readonly_test.rb`: 14 manifest rows, 0 `port`.
mod readonly {}
/// `secure_token_test.rb`: 9 manifest rows, 0 `port`.
mod secure_token {}
/// `signed_id_test.rb`: 38 manifest rows, 0 `port`.
mod signed_id {}
mod au_gaps;
/// `timestamp_test.rb`: 44 manifest rows, 23 `port`.
mod timestamp;
/// `token_for_test.rb`: 18 manifest rows, 0 `port`.
mod token_for {}
/// `touch_later_test.rb`: 11 manifest rows, 1 `port`.
mod touch_later;
/// Rows D212 re-triaged to `port` + `known_gap`.
mod up;
mod xf_becomes;
mod xq_dup;
mod xq_dup_readonly;
mod xq_primary_keys;
