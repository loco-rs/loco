//! Conformance tests, area `querying` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/querying/<module>.rs`) when porting its first test.
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::useless_conversion,
    clippy::await_holding_lock,
    clippy::type_complexity
)]

mod finder_zone;
mod hb;
mod relation_xe;
mod relations_eager;
mod rr;
mod s2_gaps;
mod xq_relations;

/// `annotate_test.rb`: 2 manifest rows, 2 `port`.
mod annotate;
/// `asynchronous_queries_test.rb`: 11 manifest rows, 0 `port`.
mod asynchronous_queries {}
/// `batches_test.rb`: 110 manifest rows, 27 `port`.
mod batches;
mod batches_bx;
mod batches_g2;
/// `bind_parameter_test.rb`: 17 manifest rows, 2 `port`.
mod bind_parameter;
mod bind_parameter_st;
mod bx_from;
/// `calculations_test.rb`: 236 manifest rows, 168 `port`.
mod calculations;
mod calculations_c3;
mod calculations_fc;
mod calculations_in;
mod calculations_q4;
mod calculations_q5;
mod calculations_sr;
mod calculations_tz;
mod calculations_xp;
mod finder_ep;
mod finder_fc;
mod finder_qr;
mod relations_qr;
mod xc_misc;
/// `column_alias_test.rb`: 1 manifest rows, 0 `port`.
mod column_alias {}
/// `excluding_test.rb`: 13 manifest rows, 12 `port`.
mod excluding;
/// `explain_test.rb`: 14 manifest rows, 11 `port`.
mod explain;
/// `explain_subscriber_test.rb`: 8 manifest rows, 0 `port`.
mod explain_subscriber;
/// `finder_test.rb`: 278 manifest rows, 166 `port`.
mod finder;
mod finder_q3;
mod finder_q4;
mod finder_q5;
mod finder_q6;
mod finder_sr;
mod finder_st;
mod finder_xp;
mod q3_gaps;
mod xb_strong;
mod xb_unprepared;
/// `finder_respond_to_test.rb`: 9 manifest rows, 0 `port`.
mod finder_respond_to {}
mod dy;
/// `null_relation_test.rb`: 14 manifest rows, 7 `port`.
mod null_relation;
/// `query_cache_test.rb`: 67 manifest rows, 0 `port`.
mod query_cache;
/// `query_logs_test.rb`: 25 manifest rows, 19 `port`.
mod query_logs;
/// `relation_test.rb`: 59 manifest rows, 7 `port`.
mod relation;
/// `relation/and_test.rb`: 3 manifest rows, 1 `port`.
mod relation__and;
/// `relation/delegation_test.rb`: 4 manifest rows, 0 `port`.
mod relation__delegation {}
/// `relation/delete_all_test.rb`: 15 manifest rows, 12 `port`.
mod relation__delete_all;
/// `relation/field_ordered_values_test.rb`: 15 manifest rows, 10 `port`.
mod relation__field_ordered_values;
/// `relation/load_async_test.rb`: 39 manifest rows, 0 `port`.
mod relation__load_async;
/// `relation/merging_test.rb`: 34 manifest rows, 2 `port`.
mod relation__merging;
/// `relation/mutation_test.rb`: 22 manifest rows, 0 `port`.
mod relation__mutation;
/// `relation/or_test.rb`: 27 manifest rows, 16 `port`.
mod relation__or;
/// `relation/order_test.rb`: 4 manifest rows, 4 `port`.
mod relation__order;
/// `relation/predicate_builder_test.rb`: 6 manifest rows, 0 `port`.
mod relation__predicate_builder {}
mod misc_xp;
/// `relation/select_test.rb`: 26 manifest rows, 7 `port`.
mod relation__select;
/// `relation/structural_compatibility_test.rb`: 4 manifest rows, 4 `port`.
mod relation__structural_compatibility;
/// `relation/update_all_test.rb`: 40 manifest rows, 11 `port`.
mod relation__update_all;
/// `relation/where_test.rb`: 64 manifest rows, 38 `port`.
mod relation__where;
/// `relation/where_chain_test.rb`: 54 manifest rows, 22 `port`.
mod relation__where_chain;
mod relation_scoping_xl;
mod relation_xl;
mod relation_xl2;
mod relation_xp;
/// `relation/where_clause_test.rb`: 22 manifest rows, 0 `port`.
mod relation__where_clause {}
mod joins_xc;
mod readonly_xc;
mod relation__update_all_r2;
mod relation__update_all_r4;
/// `relation/with_test.rb`: 17 manifest rows, 11 `port`.
mod relation__with;
/// `relations_test.rb`: 310 manifest rows, 111 `port`.
mod relations;
mod relations_cw;
mod relations_order_xc;
mod relations_p03;
mod relations_q3;
mod relations_r03;
mod relations_r12;
mod relations_r2;
mod relations_r2_create;
mod relations_r2_find;
mod relations_r5;
mod relations_rt;
mod relations_sx;
mod relations_xc;
mod relations_xn;
mod relations_xp;
mod relations_y1;
mod relations_z1;
mod unsafe_raw_sql_xc;
mod where_clause_xp;
mod xb_relation;
/// `result_test.rb`: 15 manifest rows, 0 `port`.
mod result {}
/// `sanitize_test.rb`: 22 manifest rows, 1 `port`.
mod sanitize;
/// `scoping/default_scoping_test.rb`: 96 manifest rows, 1 `port`.
mod scoping__default_scoping;
/// `scoping/named_scoping_test.rb`: 73 manifest rows, 43 `port`.
mod scoping__named_scoping;
/// `scoping/relation_scoping_test.rb`: 64 manifest rows, 7 `port`.
mod scoping__relation_scoping;
mod scoping_xp;
/// `statement_cache_test.rb`: 13 manifest rows, 2 `port`.
mod statement_cache {}
mod ql;
/// `table_metadata_test.rb`: 1 manifest rows, 0 `port`.
mod table_metadata {}
/// Unit DS (D217): default-scope, `create_with` and `unscope` rows that wait on a framework limit.
mod relation_ds;
/// `unsafe_raw_sql_test.rb`: 37 manifest rows, 10 `port`.
mod unsafe_raw_sql;
/// Rows D212 re-triaged to `port` + `known_gap`.
mod up;
mod xq_batches;
mod xq_relation_inspect;
mod xq_scoping;
