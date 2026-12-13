//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod correlated_scalar;
mod cr_features;
mod crypto;
mod crypto_messages;
mod crypto_rows;
mod custom_pk_hm_source;
mod cw_built_read;
mod cw_create_with_nested;
mod cw_extract;
mod cw_lateral;
mod cw_pg_array_bytea;
mod cw_pg_array_rows;
mod cw_pg_enum;
mod cw_pg_partials;
mod cw_pg_uuid_numbers;
mod cw_ts_quoting_adapter;
mod d1151_tsvector;
mod d1152_pg_domain;
mod d1153_advisory_lock;
mod d1155_row_compare;
mod d1156_promotion;
mod d1157_numeric_pairs;
mod d1158_mixed_widths;
mod d1550_window;
mod d1551_round_mode;
mod d1552_join_table_fixtures;
mod d1603_fulltext;
mod d1604_network;
mod d1605_interval_ops;
mod d1607_money_ops;
mod d1608_bit_ops;
mod d1609_geometry_ops;
mod d1610_xml_ops;
mod d1612_multirange;
mod d1613_range_rows;
mod d1615_custom_range;
mod d1617_fleet_ops;
mod d162_features;
mod d164_features;
mod d165_features;
mod d166_features;
mod d176_features;
mod d1_features;
