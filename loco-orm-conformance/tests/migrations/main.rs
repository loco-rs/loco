//! Conformance tests, area `migrations` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/migrations/<module>.rs`) when porting its first test.
#![recursion_limit = "512"]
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

/// Behaviour no ported test covers; it lives with loco-orm's own tests.
#[path = "../../../loco-orm/tests/own/migrations/mod.rs"]
mod own;
mod s2_gaps;

/// `active_record_schema_test.rb`: 15 manifest rows, 6 `port`.
mod active_record_schema;
/// `column_definition_test.rb`: 3 manifest rows, 3 `port`.
mod column_definition;
/// `comment_test.rb`: 17 manifest rows, 0 `port`.
mod comment;
/// `invertible_migration_test.rb`: 28 manifest rows, 23 `port`.
mod invertible_migration;
/// `migration_test.rb`: 92 manifest rows, 22 `port`.
mod migration;
/// `migration/change_schema_test.rb`: 35 manifest rows, 23 `port`.
mod migration__change_schema;
/// `migration/change_table_test.rb`: 51 manifest rows, 32 `port`.
mod migration__change_table;
/// `migration/check_constraint_test.rb`: 27 manifest rows, 10 `port`.
mod migration__check_constraint;
/// `migration/column_attributes_test.rb`: 11 manifest rows, 10 `port`.
mod migration__column_attributes;
/// `migration/column_positioning_test.rb`: 7 manifest rows, 0 `port`.
mod migration__column_positioning {}
/// `migration/columns_test.rb`: 37 manifest rows, 29 `port`.
mod migration__columns;
/// `migration/command_recorder_test.rb`: 101 manifest rows, 57 `port`.
mod migration__command_recorder;
/// `migration/compatibility_test.rb`: 60 manifest rows, 11 `port`.
mod migration__compatibility;
/// `migration/create_join_table_test.rb`: 20 manifest rows, 19 `port`.
mod migration__create_join_table;
/// `migration/exclusion_constraint_test.rb`: 13 manifest rows, 0 `port`.
mod migration__exclusion_constraint;
/// `migration/foreign_key_test.rb`: 78 manifest rows, 38 `port`.
mod migration__foreign_key;
/// `migration/index_test.rb`: 33 manifest rows, 11 `port`.
mod migration__index;
/// `migration/invalid_options_test.rb`: 5 manifest rows, 0 `port`.
mod migration__invalid_options {}
/// `migration/logger_test.rb`: 1 manifest rows, 1 `port`.
mod migration__logger {}
/// `migration/pending_migrations_test.rb`: 6 manifest rows, 4 `port`.
mod migration__pending_migrations;
/// `migration/references_foreign_key_test.rb`: 23 manifest rows, 16 `port`.
mod migration__references_foreign_key;
/// `migration/references_index_test.rb`: 12 manifest rows, 11 `port`.
mod migration__references_index;
/// `migration/references_statements_test.rb`: 22 manifest rows, 18 `port`.
mod migration__references_statements;
/// `migration/rename_table_test.rb`: 6 manifest rows, 6 `port`.
mod migration__rename_table;
/// `migration/schema_definitions_test.rb`: 8 manifest rows, 0 `port`.
mod migration__schema_definitions;
/// `migration/unique_constraint_test.rb`: 15 manifest rows, 0 `port`.
mod migration__unique_constraint;
/// `migrator_test.rb`: 35 manifest rows, 21 `port`.
mod migrator;
/// `multi_db_migrator_test.rb`: 8 manifest rows, 6 `port`.
mod multi_db_migrator;
/// `schema_dumper_test.rb`: 68 manifest rows, 0 `port`.
mod schema_dumper;
/// `schema_loading_test.rb`: 4 manifest rows, 0 `port`.
mod schema_loading {}
/// Raw catalog reads shared by the ports (foreign-key actions, checks, views).
mod catx;
/// `tasks/database_tasks_test.rb`.
mod tasks__database_tasks;
/// `view_test.rb`: 21 manifest rows, 8 `port`.
mod view;
mod xj_migration_connection;
