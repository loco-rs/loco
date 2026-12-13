//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod e3_features;
mod e4_features;
mod ea_adapter_retry;
mod ea_composite_counter;
mod ea_cte_marker;
mod ea_features;
mod ea_pg_geometric;
mod ea_pg_habtm_schema;
mod ea_pg_hstore;
mod ea_pg_infinity_rows;
mod ea_pg_money_rows;
mod ea_pg_network_rows;
mod ea_pg_partial_rows;
mod ea_pg_range;
mod ea_pg_range_infinity;
mod ea_pg_range_ops_infinite;
mod ea_pg_range_schema;
mod ea_pg_range_text;
mod ea_pg_schema_ddl_errors;
mod ea_pg_schema_qualified;
mod ea_pool_keepalive;
mod ea_prevent_writes_rows;
mod ea_scope_group;
mod ea_sqlite_config_rows;
mod ea_through_alias;
mod eg_features;
mod enc_rows_api;
mod enc_rows_primitives;
mod enc_rows_providers;
mod encryption;
mod encryption_attrs;
mod encryption_binary;
mod encryption_model_api;
mod encryption_providers;
mod encryption_unique_fixtures;
mod ep_features;
mod fc_features;
mod fc_raw_features;
mod features_json_columns;
mod features_multiple_databases;
mod features_pagination;
mod features_raw_sql;
mod features_read_replicas;
mod features_savepoints;
mod features_typed_joins;
mod features_uuid_keys;
mod features_validations;
mod filter_attributes_inherit;
