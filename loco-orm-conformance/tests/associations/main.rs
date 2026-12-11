//! Conformance tests, area `associations` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/associations/<module>.rs`) when porting its first test.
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

mod common;
mod rr;

/// `associations_test.rb`: 136 manifest rows, 32 `port`.
mod associations;
mod associations__bidirectional_destroy_dependencies;
/// `associations/callbacks_test.rb`: 18 manifest rows, 0 `port`.
mod associations__callbacks;
/// `associations/deprecation_test.rb`: 21 manifest rows, 0 `port`.
mod associations__deprecation;
mod associations__eager_load_includes_full_sti_class;
mod associations__misc_xp;
mod associations__sti_build;
mod associations__sx_unsaved;
mod associations_a6;
mod associations_a6_gaps;
mod associations_as;
mod associations_au_gaps;
mod associations_aw;
mod associations_ds;
mod associations_dt;
mod associations_ep;
mod associations_h3;
mod associations_hb;
mod associations_hb_gaps;
mod associations_hc;
mod associations_pl;
mod associations_t4;
mod associations_va_gaps;
mod associations_y1;
/// `delegated_type_test.rb` (unit DT, D235).
mod delegated_type;
mod kq;
/// `associations/bidirectional_destroy_dependencies_test.rb`: 3 manifest rows, 2 `port`.
mod xb_target;
/// `associations/eager_load_includes_full_sti_class_test.rb`: 8 manifest rows, 0 `port`.
/// `associations/extension_test.rb`: 12 manifest rows, 0 `port`.
mod associations__extension {}
/// `associations/has_one_associations_test.rb`: 105 manifest rows, 23 `port`.
mod associations__has_one_associations;
/// `associations/has_one_through_associations_test.rb`: 52 manifest rows, 13 `port`.
mod associations__has_one_through_associations;
/// `associations/has_one_through_disable_joins_associations_test.rb`: 5 manifest rows, 0 `port`.
mod associations__has_one_through_disable_joins_associations;
/// `associations/inner_join_association_test.rb`: 31 manifest rows, 15 `port`.
mod associations__inner_join_association;
/// `associations/inverse_associations_test.rb`: 93 manifest rows, 35 `port`.
mod associations__inverse_associations;
/// `associations/left_outer_join_association_test.rb`: 19 manifest rows, 9 `port`.
mod associations__left_outer_join_association;
mod has_one_g2;
mod has_one_xn;
/// `associations/nested_error_test.rb`: 4 manifest rows, 0 `port`.
mod associations__nested_error {}
mod a3_gaps;
/// `associations/required_test.rb`: 7 manifest rows, 2 `port`.
mod associations__required;
/// `habtm_destroy_order_test.rb`: 4 manifest rows, 0 `port`.
mod habtm_destroy_order {}
mod inverse_xi;
mod inverse_xl;
/// `reflection_test.rb`: 77 manifest rows, 3 `port`.
mod reflection;
/// `reflection_test.rb`, the schema-reflection rows (unit S2, D120).
mod schema_reflection;
/// Rows D212 re-triaged to `port` + `known_gap`.
mod up;
mod xc_reflection;
mod xq_inverse_load;
