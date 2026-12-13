//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#![recursion_limit = "256"]

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod aw_features;
mod b2_features;
mod b7e_features;
mod b7m_features;
mod b7p_features;
mod b7s_features;
mod b7w_features;
mod be_dump_pg_range_uuid;
mod be_features;
mod be_fixtures_files;
mod be_fixtures_rows;
mod be_json_key_order;
mod be_locale;
mod be_pg_active_schema;
mod be_pg_constraints;
mod be_pg_custom_multirange;
mod be_pg_enum;
mod be_pg_numbers;
mod be_pg_quoting;
mod be_pg_schema_rows;
mod be_pg_serial;
mod be_pg_text_limit;
mod be_pg_timestamp;
mod be_pg_uuid_rows;
mod be_pg_warnings;
mod be_prevent_writes_cursor;
mod be_sqlite_roundtrip;
mod bk_built_children;
mod bk_extensions;
mod bk_foreign_tables;
mod bk_pg_session;
mod bm_features;
mod bx_features;
mod c1_features;
mod c2_features;
mod c3_features;
mod callbacks_chain;
mod cast_decimal;
mod cb_build_added;
mod cd_features;
mod ck_features;
mod ck_through_more;
mod cm_fk_restrict;
mod cm_json_bool;
mod cm_update_all_expr;
mod co_features;
mod collation_reflect;
mod correlate_alias;
