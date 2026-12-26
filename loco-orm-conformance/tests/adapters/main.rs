//! Conformance tests, area `adapters` (D3004): one module per Rails adapter test file, one test
//! per manifest row, named exactly after its id. See PORTING.md.
#![allow(
    clippy::manual_assert,
    reason = "conformance tests fail by panic, not by assert"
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

mod adapter;
mod adapter_connection;
mod adapter_reflection;
mod adapter_schema_ops;
mod connection_pool;
mod database_statements;
mod dbconsole;
mod hot_compatibility;
mod pg_adapter_exec;
mod pg_adapter_warnings;
mod pg_array;
mod pg_bytea;
mod pg_connection_settings;
mod pg_datatype_columns;
mod pg_distinct;
mod pg_enum;
mod pg_enum_dump;
mod pg_enum_schemas;
mod pg_g2;
mod pg_geometric;
mod pg_hstore_rows;
mod pg_misc_types;
mod pg_numbers;
mod pg_optimizer_hints;
mod pg_quoting;
mod pg_quoting_names;
mod pg_timestamp;
mod pg_type_dumps;
mod pg_type_lookup;
mod pg_utils;
mod pg_uuid;
mod pg_uuid_dump;
mod pg_xn;
mod postgresql_active_schema;
mod postgresql_adapter_bits;
mod postgresql_adapter_indexes;
mod postgresql_adapter_keys;
mod postgresql_array;
mod postgresql_array_zone;
mod postgresql_change_schema;
mod postgresql_cidr;
mod postgresql_citext;
mod postgresql_collation;
mod postgresql_datatype;
mod postgresql_date;
mod postgresql_enum;
mod postgresql_extension_migration;
mod postgresql_foreign_table;
mod postgresql_infinity;
mod postgresql_interval;
mod postgresql_invertible_migration;
mod postgresql_money;
mod postgresql_network;
mod postgresql_postgresql_adapter;
mod postgresql_range;
mod postgresql_schema;
mod postgresql_schema_authorization;
mod postgresql_schema_options;
mod postgresql_serial;
mod postgresql_timestamp;
mod postgresql_timestamp_zone;
mod postgresql_transactions;
mod postgresql_uuid;
mod postgresql_virtual_column;
mod primary_class;
mod reaper;
mod schema_cache_lookups;
mod sqlite3_adapter;
mod sqlite3_adapter_reflect;
mod sqlite3_collation;
mod sqlite3_copy_table;
mod sqlite3_quoting;
mod test_databases;
mod type_lookup;
mod xb_verify;
mod xg_pg_adapter;

// unit XM (D3203..)
mod adapter_explain;
mod adapter_query_cache;
mod bind_parameter;
mod pg_connection_logs;
mod postgresql_range_schema;
mod postgresql_range_zone;
mod sqlite3_virtual_column;
mod sqlite3_virtual_table;
mod xg_pg_coders;
mod xj_pg_connection;
mod xm_pg_bit_string;
mod xm_pg_composite;
mod xm_pg_connection;
mod xm_pg_datatype;
mod xm_pg_deferred;
mod xm_pg_integrity;
mod xm_pg_prepared;
mod xm_pg_support;
mod xm_pg_types;
mod xq_adapter_inspect;
mod xq_bytea_to_sql;
mod xq_hstore_coder;
mod xq_pg_array_inspect;
