//! loco-orm integration tests (misc/11, misc/6, misc/7, misc/8, 17 single-file binaries). Each module below was its own test binary; it
//! shares the one `scratch`/`common` declared below, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]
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

#[path = "../w4_support/common.rs"]
mod common;
#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[path = "../faultproxy/mod.rs"]
mod faultproxy;

mod array_widths;
mod at_features_b;
mod automatic_inverse;
mod be_pool_stat;
mod begin_guard;
mod bulk_lock_version;
mod carried_callbacks;
mod cascade_in_memory;
mod check_text;
mod clear_statement;
mod collection_reads;
mod column_names;
mod connect_errors;
mod counter_reads;
mod current_db;
mod db_error_classes;
mod default_values;
mod disabled_joins_order;
mod drafts_and_attributes;
mod encrypted_rules;
mod features_pool_config;
mod found_once;
mod gone_record;
mod graph_assignment;
mod graph_order;
mod graph_owner_seen;
mod grp_misc_11;
mod grp_misc_6;
mod grp_misc_7;
mod grp_misc_8;
mod hooks_with_database;
mod json_scalars;
mod kpi12_apps;
mod kpi15_faults;
mod lock_off;
mod long_lists;
mod model_callbacks;
mod model_names;
mod morph_by_column;
mod moved_futures;
mod new_records;
mod p1_direct_reads;
mod p1_direct_reads_taint;
mod pool_dropped;
mod pool_flood;
mod proof_pg;
mod qr_pg_unlogged;
mod qr_pool_runtime;
mod readonly_columns;
mod relation_creates;
mod relation_scope_info;
mod rollback_callbacks;
mod rr_features;
mod runtime_attributes;
mod runtime_ended;
mod scope_aliases;
mod scope_joins;
mod scopes_of_loading_models;
mod sqlite_open_race;
mod sqlite_slow;
mod sqlite_stream;
mod sqlite_transactions;
mod sqlite_write_once;
mod sqlite_write_queue;
mod sr_pool_preconnect;
mod sr_role_pool_size;
mod st_db_task_rows;
mod st_stress_pg;
mod stale_delete;
mod statement_names;
mod strict_aggregates;
mod through_annotations;
mod tracked_change;
mod tracked_dirty;
mod tracked_normalize;
mod unawaited_write;
mod unseen_scope_error;
mod validation_messages;
mod value_round_trip;
mod xd_pool;
