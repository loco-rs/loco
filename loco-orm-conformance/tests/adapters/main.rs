//! Conformance tests, area `adapters` (D3004): one module per Rails adapter test file, one test
//! per manifest row, named exactly after its id. See PORTING.md.
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::useless_conversion,
    clippy::await_holding_lock,
    clippy::type_complexity
)]

mod adapter;
mod database_statements;
mod pg_adapter_warnings;
mod pg_array;
mod pg_bytea;
mod pg_connection;
mod pg_datatype;
mod pg_enum;
mod pg_numbers;
mod pg_quoting;
mod pg_quoting_names;
mod pg_timestamp;
mod pg_uuid;
mod postgresql_array;
mod postgresql_enum;
mod postgresql_postgresql_adapter;
mod postgresql_timestamp;
mod postgresql_uuid;
mod sqlite3_adapter;
mod sqlite3_adapter_reflect;
mod sqlite3_quoting;
mod postgresql_serial;
mod postgresql_foreign_table;
mod postgresql_transactions;
mod postgresql_collation;
mod sqlite3_collation;
mod postgresql_virtual_column;
mod sqlite3_virtual_column;
mod postgresql_invertible_migration;
mod postgresql_extension_migration;
mod postgresql_change_schema;
mod postgresql_schema;
