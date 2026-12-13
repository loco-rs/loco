//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod a1_features;
mod a2_features;
mod a3_features;
mod a4_features;
mod ab_features;
mod adapter_truncate;
mod ag_adapter_errors;
mod ag_change_column;
mod ag_create_database;
mod ag_decimal_aggregate;
mod ag_features;
mod ag_nested_callbacks;
mod ag_params_composite_id;
mod ag_pg_array_more;
mod ag_pg_array_rows;
mod ag_structure_options;
mod ag_unsaved_owner;
mod ah_filter_inherit;
mod ah_pg_buckets;
mod ah_pg_schema;
mod ah_pg_two_row;
mod ar_count_filtered;
mod ar_count_for;
mod ar_count_keyed;
mod ar_count_twice;
mod ar_database_configurations;
mod ar_default_eager;
mod ar_eager_filter;
mod ar_grouping;
mod ar_is_scope;
mod ar_keyset;
mod ar_limit_per_parent;
mod ar_loaded_parts;
mod ar_pg_bucket_rows;
mod ar_prevent_writes_rows;
mod ar_projection;
mod ar_scope_join;
mod ar_select_loads;
mod ar_strict_declared;
mod ar_strict_loading;
mod ar_strict_n_plus_one;
mod ar_strict_propagation;
mod ar_with_count;
mod at_features;
mod at_features_c;
mod at_float_enum;
mod au_features;
