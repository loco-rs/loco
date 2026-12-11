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
mod dy;
mod rr;

/// `associations_test.rb`: 136 manifest rows, 32 `port`.
mod associations;
/// `associations/belongs_to_associations_test.rb`: 177 manifest rows, 73 `port`.
mod associations__belongs_to_associations;
/// `associations/bidirectional_destroy_dependencies_test.rb`: 3 manifest rows, 2 `port`.
mod associations__bidirectional_destroy_dependencies;
/// `associations/callbacks_test.rb`: 18 manifest rows, 0 `port`.
mod associations__callbacks;
/// `associations/cascaded_eager_loading_test.rb`: 27 manifest rows, 20 `port`.
mod associations__cascaded_eager_loading;
/// `associations/deprecation_test.rb`: 21 manifest rows, 0 `port`.
mod associations__deprecation;
/// `associations/eager_test.rb`: 199 manifest rows, 132 `port`.
mod associations__eager;
mod associations__eager_xp;
mod associations__has_many_h3;
mod associations__has_many_h4;
mod associations__has_many_hm;
mod associations__has_many_xp;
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
mod associations_h3_gaps;
mod associations_hb;
mod associations_hb_gaps;
mod associations_hc;
mod associations_ht;
mod associations_pl;
mod associations_t4;
mod associations_va_gaps;
mod associations_y1;
/// `delegated_type_test.rb` (unit DT, D235).
mod delegated_type;
mod deprecated_z1;
mod kq;
/// `associations/eager_load_includes_full_sti_class_test.rb`: 8 manifest rows, 0 `port`.
mod associations__eager_load_includes_full_sti_class {}
mod associations__belongs_to_required;
/// `associations/eager_load_nested_include_test.rb`: 2 manifest rows, 2 `port`.
mod associations__eager_load_nested_include;
/// `associations/eager_singularization_test.rb`: 6 manifest rows, 5 `port`.
mod associations__eager_singularization;
/// `associations/extension_test.rb`: 12 manifest rows, 0 `port`.
mod associations__extension {}
/// `associations/has_and_belongs_to_many_associations_test.rb`: 96 manifest rows, 34 `port`.
mod associations__has_and_belongs_to_many_associations;
/// `associations/has_many_associations_test.rb`: 321 manifest rows, 125 `port`.
mod associations__has_many_associations;
/// `associations/has_many_through_associations_test.rb`: 172 manifest rows, 48 `port`.
mod associations__has_many_through_associations;
/// `associations/has_many_through_disable_joins_associations_test.rb`: 29 manifest rows, 0 `port`.
mod associations__has_many_through_disable_joins_associations;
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
/// `associations/join_model_test.rb`: 102 manifest rows, 57 `port`.
mod associations__join_model;
/// `associations/left_outer_join_association_test.rb`: 19 manifest rows, 9 `port`.
mod associations__left_outer_join_association;
mod has_one_g2;
/// `associations/nested_error_test.rb`: 4 manifest rows, 0 `port`.
mod associations__nested_error {}
mod a3_gaps;
mod a5;
mod a5_gaps;
mod a5_nested;
mod ab;
/// `associations/nested_through_associations_test.rb`: 64 manifest rows, 44 `port`.
mod associations__nested_through_associations;
/// `associations/required_test.rb`: 7 manifest rows, 2 `port`.
mod associations__required;
/// `autosave_association_test.rb`: 183 manifest rows, 2 `port`.
mod autosave_association;
mod autosave_i3;
mod b2;
/// `counter_cache_test.rb`: 58 manifest rows, 22 `port`.
mod counter_cache;
/// `habtm_destroy_order_test.rb`: 4 manifest rows, 0 `port`.
mod habtm_destroy_order {}
/// `strict_loading_test.rb`: 57 manifest rows, 6 `port`.
mod ea;
/// `nested_attributes_test.rb`: 130 manifest rows, 0 `port`.
mod nested_attributes;
/// `reflection_test.rb`: 77 manifest rows, 3 `port`.
mod reflection;
/// `reflection_test.rb`, the schema-reflection rows (unit S2, D120).
mod schema_reflection;
mod strict_loading;
/// Rows D212 re-triaged to `port` + `known_gap`.
mod up;
