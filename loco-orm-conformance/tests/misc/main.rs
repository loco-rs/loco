//! Conformance tests, area `misc` (D255): one module per batch file, one test per manifest row,
//! named exactly after its id. See PORTING.md.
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

mod adapter_truncate;
mod base_attribute_methods;
mod base_connected_to;
mod base_r04;
mod base_r17;
mod base_test;
mod base_xl;
mod base_zone;
mod cache_key;
mod connection_handler_config;
mod connection_handlers_multi_db;
mod connection_handlers_sharding;
mod connection_handling;
mod connection_swapping_nested;
mod database_configurations;
mod database_selector;
mod database_tasks_current;
mod database_url;
mod database_url_env;
mod disconnect_all;
mod fixture_set_file;
mod fixtures_accessors;
mod fixtures_connections;
mod fixtures_files;
mod fixtures_identify;
mod fixtures_loader;
mod hash_config;
mod i18n;
mod inherited;
mod instrumentation;
mod log_subscriber_format;
mod multidb_typed;
mod multiple_db_routing;
mod named_roles;
mod pg_database_tasks;
mod pg_prevent_writes;
mod pg_rake;
mod prevent_writes;
mod query_assertions;
mod quoting;
mod quoting_ansi;
mod r10;
mod r14_config;
mod resolver;
mod shard_keys;
mod shard_selector;
mod small;
mod sqlite_config;
mod sqlite_rake;
mod sqlite_transaction;
mod strict_event;
mod test_fixtures;
mod url_config;
mod xf_fixtures_bulk;
mod xg_async;
mod xg_base;
mod xh_base;
mod xj_connection_handler;
mod xj_connection_management;
mod xj_multi_pool;
mod xj_sharding_tasks;
mod xm_inspect;
mod xm_multiple_db;
mod xn_fixtures;
mod xo_foxy;
mod xp_fixtures;
mod xq_base;
mod xq_equality;
mod xq_inspect;
mod xq_reload;
