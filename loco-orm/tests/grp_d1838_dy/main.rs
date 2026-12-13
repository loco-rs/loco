//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod d1838_cast;
mod d1838_errors_api;
mod d1838_joinable_callbacks;
mod d1838_key_derivation;
mod d1838_raw_sanitize;
mod d1838_routing_messages;
mod d1838_schema_cache;
mod d1838_seeded_morph;
mod d1838_time_zone;
mod d1857_serializable;
mod d185_features;
mod d187_features;
mod d1903_sti_morph;
mod d1906_columns_hash;
mod d1918_unique_details;
mod d191_features;
mod d1927_assoc_ext;
mod d1934_change_column_null;
mod d1940_dependent;
mod d1953_messages;
mod d2613_invert_where;
mod d262_features;
mod d2700_errors_values;
mod d2701_json_order;
mod d2702_query_assertions;
mod d2_features;
mod d643_json_path;
mod d679_fulltext;
mod d960_features;
mod d960_schema;
mod d961_interval;
mod d962_enum_schema;
mod d963_range;
mod d965_infinity;
mod d966_money;
mod d967_serial;
mod d968_citext;
mod d970_sqlite_config;
mod d972_ignore_case;
mod d973_unencrypted;
mod date_fn;
mod date_trunc;
mod day_series;
mod db_error_classes_co;
mod dj_features;
mod ds_features;
mod dt_features;
mod dy_features;
