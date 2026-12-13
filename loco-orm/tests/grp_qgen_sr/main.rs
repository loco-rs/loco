//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod qgen_kpi14;
mod qgen_kpi14b;
mod qgen_kpi14c;
mod qgen_kpi14d;
mod ql_features;
mod qr_hash_config;
mod qr_multi_db;
mod qr_null_relation;
mod qr_pg_composite;
mod qr_pg_connection;
mod qr_pg_hints;
mod qr_pg_integrity;
mod qr_pg_interval;
mod qr_pg_rename_table;
mod qr_pg_xml;
mod qr_virtual_column;
mod r1_features;
mod r2_blocks;
mod r2_events;
mod r2_features;
mod r2_migrator;
mod r2_recorder;
mod r3_features;
mod r4_features;
mod r5_features;
mod regress_g1;
mod rq_features;
mod rt_features;
mod s1_features;
mod s2_features;
mod sa_features;
mod sc_default_load_features;
mod sc_features;
mod sc_none_features;
mod sg_features;
mod so_features;
mod sr_char;
mod sr_char_bpchar;
mod sr_connected_to;
mod sr_days_between;
mod sr_deadlock;
mod sr_generated;
mod sr_pg_bits;
mod sr_pg_shapes;
mod sr_prevent_writes_nested;
mod sr_tree;
