//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod fixtures_accessors;
mod fixtures_assoc;
mod fixtures_cache;
mod fixtures_chunking;
mod fixtures_extras;
mod fixtures_features;
mod fixtures_files;
mod fixtures_identify;
mod fixtures_multidb;
mod fixtures_sequences;
mod fixtures_template;
mod fixtures_transaction;
mod fixtures_uuid;
mod g2_features;
mod generated_columns;
mod hb_features;
mod hc_features;
mod hm_features;
mod hp_bind_parameter;
mod hp_pg_bit_string;
mod hp_pg_bytea;
mod hp_pg_citext;
mod hp_pg_infinity;
mod hp_pg_money;
mod hp_pg_network;
mod hp_pg_single_rows;
mod hp_pg_uuid;
mod hp_sqlite_adapter;
mod hp_sqlite_live_rebuild;
mod ht_features;
mod hy_required;
mod i1_features;
mod i3_features;
mod ij_features;
