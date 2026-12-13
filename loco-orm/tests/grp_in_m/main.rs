//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

#[allow(dead_code)]
#[path = "../w4_support/common.rs"]
mod common;

mod in_adapter_batch;
mod in_allow_retry;
mod in_array_elements;
mod in_array_multidim;
mod in_attr_uuid_array;
mod in_columns_for_distinct;
mod in_distinct_on;
mod in_joinable;
mod in_json_array;
mod in_lenient_json;
mod in_native_enum;
mod in_pg_infinity;
mod in_pg_money;
mod in_pg_network_serial;
mod in_pg_opclass;
mod in_quoting;
mod in_raw_from;
mod in_raw_statements;
mod instrument;
mod integrity_sqlite;
mod inverse_related_find;
mod join_derived_agg;
mod js_features;
mod json_text;
mod k1_features;
mod kpi12_agg;
mod kpi12_ctx;
mod kpi12_distinct;
mod kpi12_elock;
mod kpi12_fs;
mod kpi12_join;
mod kpi12_lock;
mod kpi12_migrate;
mod kpi12_misc;
mod kpi12_preload;
mod kpi12_query;
mod kpi12_rel;
mod kpi12_scope;
mod kpi12_sets;
mod kpi12_soft;
mod kpi12_sshape;
mod kpi12_sval;
mod kpi12_types;
mod kpi12_valid;
mod kpi15_faults_sqlite;
mod l1_features;
mod lt_features;
