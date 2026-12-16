//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../../w4_support/scratch.rs"]
mod scratch;

#[path = "../../w4_support/common.rs"]
mod common;

mod m2_features;
mod mg_fk_alias;
mod mg_implied_columns;
mod mg_query_features;
mod mi_features;
mod missing_through;
mod ms_features;
mod mu_features;
mod multiple_db_rows;
mod n2_features;
mod na_features;
mod no_touch_expr;
mod nq_features;
mod optimizer_hints;
mod p1_features;
mod pg_enum_ddl;
mod pg_foreign_table;
mod pg_invertible;
mod pg_oid;
mod pg_prepared_statements;
mod pg_sequences;
mod pk_features;
mod pl_features;
mod polymorphic_preload_multi_type;
mod proof_pc;
mod proof_pe;
mod py_correlated_scalar;
mod py_held;
mod py_pg_rename_table;
mod py_pg_xml;
mod py_sqlite_config;
mod q2_features;
mod q2_query_cache;
mod q3_features;
mod q4_features;
mod q4_find_many;
mod q5_features;
mod q_features;
mod rails_methods;
