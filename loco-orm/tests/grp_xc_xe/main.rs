//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#![recursion_limit = "512"]

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

mod xc_allow_retry;
mod xc_autosave_validate_false;
mod xc_callback_order;
mod xc_callbacks_touch;
mod xc_callbacks_x3;
mod xc_change_column_keeps;
mod xc_connection;
mod xc_constraint_names;
mod xc_ddl_snapshots;
mod xc_dependent_has_one;
mod xc_dependent_restrict;
mod xc_destroy_async;
mod xc_join_table_names;
mod xc_join_text;
mod xc_migrations_x2;
mod xc_morph_dependent;
mod xc_multiparameter;
mod xc_nested_deep;
mod xc_nested_limits;
mod xc_order_text;
mod xc_pg_deferred_constraints;
mod xc_pg_dump_types;
mod xc_pg_reflected_types;
mod xc_pg_schema_qualified;
mod xc_prevent_writes;
mod xc_references;
mod xc_rename_column_index;
mod xc_routed_reads;
mod xc_routed_roles;
mod xc_serialize_store;
mod xc_upsert_stamps;
mod xc_validate_options;
mod xd_array_funcs;
mod xe_callback_order;
mod xe_constraint_names;
mod xe_decimal_cast;
mod xe_encryption_digest;
mod xe_find_create;
mod xe_partial_attrs;
mod xe_raw_savepoint;
mod xe_sti_morph_has_many;
mod xe_through;
