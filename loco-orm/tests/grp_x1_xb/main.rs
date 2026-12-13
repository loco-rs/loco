//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod x1_features;
mod xa_async;
mod xa_attributes;
mod xa_attrtypes;
mod xa_cursor_stmts;
mod xa_features;
mod xa_fixtures;
mod xa_insertall;
mod xa_normalizes;
mod xa_predicates;
mod xa_stmt_count;
mod xb_aggregate_limit;
mod xb_commit_order;
mod xb_compress_config;
mod xb_datetimes;
mod xb_encryption;
mod xb_exists_polymorphic;
mod xb_fixtures;
mod xb_loading_then;
mod xb_reset_token;
mod xb_sqlite_config;
mod xb_transient_validate;
mod xb_truncate;
