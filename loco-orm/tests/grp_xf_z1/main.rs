//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod xf_db_enum_also;
mod xf_decimal_scale;
mod xf_dynamic_callbacks;
mod xf_encrypt_unique;
mod xf_group_expr;
mod xf_lifecycle;
mod xf_managed_option;
mod xf_stale_text;
mod xf_statements;
mod xf_time_column;
mod xf_touch;
mod xf_update_column_order;
mod xf_validations;
mod xi_attr_builtin;
mod xi_callback_inherit;
mod xi_callback_order;
mod xi_clear_changes;
mod xi_decimal_read;
mod xi_destroyed_by_assoc;
mod xi_enum_label;
mod xi_error_size;
mod xi_find_each_includes;
mod xi_has_one_assign;
mod xi_i18n_messages;
mod xi_preload_hops;
mod xi_self_exists;
mod xi_strict_assoc_option;
mod xi_validate_options;
mod xj_required;
mod xj_trial;
mod xj_views;
mod xk_connection_id;
mod xk_statement_names;
mod xk_zone;
mod y1_features;
mod z1_features;
