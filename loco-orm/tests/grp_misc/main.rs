//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod ar_change_exists;
mod ar_create_database_rows;
mod bk_prevent_writes;
mod bk_structure_options;
mod d1030_pg_text_types;
mod kpi12_stream;
mod kq_features;
mod pg_foreign_table_sa;
mod py_sqlite_isolation;
mod r2_views;
mod w2b_persistence;
mod xa_tokens;
