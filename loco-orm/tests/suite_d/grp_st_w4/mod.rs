//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

use crate::scratch;

use crate::common;
#[allow(dead_code)]
#[path = "../../w4_support/migrations/mod.rs"]
mod migrations;

mod p9_bare_write;
mod st_array_mutate;
mod st_database_tasks;
mod st_database_url;
mod st_distinct_order;
mod st_dump_collation;
mod st_fixture_folder;
mod st_load_schema;
mod st_log_filter;
mod st_ltree;
mod st_migrate_data;
mod st_pg_bit_prepare;
mod st_pg_point_hash;
mod st_pg_schema_rows;
mod st_pinned_db;
mod st_pinned_tx;
mod st_pool_settings;
mod st_prepare;
mod st_prevent_writes;
mod st_pw_cursor;
mod st_roles;
mod st_schema_dump;
mod st_schema_names;
mod st_schema_round_trip;
mod st_sqlite_config;
mod st_structure;
mod st_structure_flags;
mod st_truncate;
mod st_utc_times;
mod sx_after_validation;
mod sx_change_default_to;
mod sx_insert_many_default;
mod sx_sis_inflection;
mod sx_unsaved_reads;
mod t1_features;
mod t2_features;
mod t3_features;
mod t4_features;
mod to_features;
mod touch_scopes;
mod tx_body_rollback;
mod tx_features;
mod unsaved_owner;
mod v1_validations;
mod va_features;
mod vi2_features;
mod vi_features;
mod w1_features;
mod w1_query;
mod w2_features;
mod w2a_persistence;
mod w2c_locking;
mod w2c_touch;
mod w2e_rails_attr_names;
mod w2e_validations;
mod w2f_rails_migration_names;
mod w2g_scopes;
mod w4_drift;
mod w4_macro;
