//! Conformance tests, area `querying` (PLAN §4.5), the relation and scoping rows; split out of
//! `tests/querying` so each test binary builds in bounded memory: one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
#![allow(
    clippy::manual_assert,
    reason = "conformance tests fail by panic, not by assert"
)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::items_after_statements,
    clippy::float_cmp,
    reason = "test code"
)]
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::useless_conversion,
    clippy::await_holding_lock,
    clippy::type_complexity,
    reason = "a test is named after its Rails test, and a port keeps the statements of that test"
)]

/// `excluding_test.rb`: 13 manifest rows, 12 `port`.
mod after_block;
mod excluding;
/// `null_relation_test.rb`: 14 manifest rows, 7 `port`.
mod null_relation;
mod readonly_xc;
/// `relation_test.rb`: 59 manifest rows, 7 `port`.
mod relation;
/// `relation/and_test.rb`: 3 manifest rows, 1 `port`.
mod relation__and;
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
/// `relation/select_test.rb`: 26 manifest rows, 7 `port`.
mod relation__select;
/// `relation/structural_compatibility_test.rb`: 4 manifest rows, 4 `port`.
mod relation__structural_compatibility;
/// `relation/update_all_test.rb`: 40 manifest rows, 11 `port`.
mod relation__update_all;
mod relation__update_all_r2;
mod relation__update_all_r4;
/// `relation/where_test.rb`: 64 manifest rows, 38 `port`.
mod relation__where;
/// `relation/where_chain_test.rb`: 54 manifest rows, 22 `port`.
mod relation__where_chain;
/// `relation/with_test.rb`: 17 manifest rows, 11 `port`.
mod relation__with;
/// Unit DS (D217): default-scope, `create_with` and `unscope` rows that wait on a framework limit.
mod relation_ds;
mod relation_scoping_xl;
mod relation_xe;
mod relation_xl;
mod relation_xl2;
mod relation_xp;
/// `relations_test.rb`: 310 manifest rows, 111 `port`.
mod relations;
mod relations_cw;
mod relations_eager;
mod relations_order_xc;
mod relations_p03;
mod relations_q3;
mod relations_qr;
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
/// `scoping/default_scoping_test.rb`: 96 manifest rows, 1 `port`.
mod scoping__default_scoping;
/// `scoping/named_scoping_test.rb`: 73 manifest rows, 43 `port`.
mod scoping__named_scoping;
/// `scoping/relation_scoping_test.rb`: 64 manifest rows, 7 `port`.
mod scoping__relation_scoping;
mod scoping_xp;
mod xb_relation;
mod xq_relation_inspect;
mod xq_relations;
mod xq_scoping;
