//! Conformance tests, area `arel` (PLAN §4.5): one module per Rails test file,
//! one test per manifest row, named exactly after its id. See PORTING.md.
//!
//! A module still written `mod x {}` has no ports yet; give it a file
//! (`tests/arel/<module>.rs`) when porting its first test.
#![allow(
    clippy::items_after_statements,
    clippy::similar_names,
    clippy::too_many_lines,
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

mod arel__attributes;
/// `arel/attributes/attribute_test.rb`: 128 manifest rows, 82 `port`.
mod arel__attributes__attribute;
/// `arel/attributes/math_test.rb`: 10 manifest rows, 10 `port`.
mod arel__attributes__math;
mod arel__collectors;
/// `arel/attributes_test.rb`: 3 manifest rows, 0 `port`.
mod xb_to_sql;
mod xk_arel_rows;
/// `arel/collectors/bind_test.rb`: 1 manifest rows, 0 `port`.
mod arel__collectors__bind {}
/// `arel/collectors/composite_test.rb`: 2 manifest rows, 0 `port`.
mod arel__collectors__composite {}
/// `arel/collectors/sql_string_test.rb`: 2 manifest rows, 0 `port`.
mod arel__collectors__sql_string {}
/// `arel/collectors/substitute_bind_collector_test.rb`: 2 manifest rows, 0 `port`.
mod arel__collectors__substitute_bind_collector {}
/// `arel/crud_test.rb`: 3 manifest rows, 0 `port`.
mod arel__crud;
/// `arel/delete_manager_test.rb`: 5 manifest rows, 3 `port`.
mod arel__delete_manager;
/// `arel/factory_methods_test.rb`: 11 manifest rows, 0 `port`.
mod arel__factory_methods;
/// `arel/insert_manager_test.rb`: 19 manifest rows, 8 `port`.
mod arel__insert_manager;
/// `arel/nodes_test.rb`: 1 manifest rows, 0 `port`.
mod arel__nodes {}
/// `arel/nodes/and_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__and {}
/// `arel/nodes/as_test.rb`: 6 manifest rows, 0 `port`.
mod arel__nodes__as {}
mod xc_nodes;
mod xc_nodes2;
mod xc_nodes3;
/// `arel/nodes/ascending_test.rb`: 7 manifest rows, 0 `port`.
mod arel__nodes__ascending {}
/// `arel/nodes/bin_test.rb`: 5 manifest rows, 0 `port`.
mod arel__nodes__bin {}
/// `arel/nodes/binary_test.rb`: 2 manifest rows, 0 `port`.
mod arel__nodes__binary {}
/// `arel/nodes/bind_param_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__bind_param {}
/// `arel/nodes/bound_sql_literal_test.rb`: 2 manifest rows, 0 `port`.
mod arel__nodes__bound_sql_literal {}
/// `arel/nodes/case_test.rb`: 6 manifest rows, 0 `port`.
mod arel__nodes__case;
/// `arel/nodes/casted_test.rb`: 1 manifest rows, 0 `port`.
mod arel__nodes__casted {}
/// `arel/nodes/comment_test.rb`: 2 manifest rows, 0 `port`.
mod arel__nodes__comment {}
/// `arel/nodes/count_test.rb`: 4 manifest rows, 2 `port`.
mod arel__nodes__count;
/// `arel/nodes/cte_test.rb`: 4 manifest rows, 0 `port`.
mod arel__nodes__cte {}
/// `arel/nodes/delete_statement_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__delete_statement {}
/// `arel/nodes/descending_test.rb`: 7 manifest rows, 0 `port`.
mod arel__nodes__descending {}
/// `arel/nodes/distinct_test.rb`: 2 manifest rows, 0 `port`.
mod arel__nodes__distinct {}
/// `arel/nodes/equality_test.rb`: 5 manifest rows, 0 `port`.
mod arel__nodes__equality;
/// `arel/nodes/extract_test.rb`: 5 manifest rows, 2 `port`.
mod arel__nodes__extract;
/// `arel/nodes/false_test.rb`: 2 manifest rows, 0 `port`.
mod arel__nodes__false {}
/// `arel/nodes/filter_test.rb`: 3 manifest rows, 3 `port`.
mod arel__nodes__filter;
/// `arel/nodes/fragments_test.rb`: 4 manifest rows, 0 `port`.
mod arel__nodes__fragments {}
/// `arel/nodes/grouping_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__grouping {}
/// `arel/nodes/homogeneous_in_test.rb`: 2 manifest rows, 0 `port`.
mod arel__nodes__homogeneous_in;
/// `arel/nodes/infix_operation_test.rb`: 5 manifest rows, 0 `port`.
mod arel__nodes__infix_operation {}
/// `arel/nodes/insert_statement_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__insert_statement {}
/// `arel/nodes/named_function_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__named_function {}
/// `arel/nodes/node_test.rb`: 2 manifest rows, 0 `port`.
mod arel__nodes__node {}
/// `arel/nodes/not_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__not {}
/// `arel/nodes/or_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__or {}
/// `arel/nodes/over_test.rb`: 7 manifest rows, 3 `port`.
mod arel__nodes__over;
/// `arel/nodes/select_core_test.rb`: 4 manifest rows, 0 `port`.
mod arel__nodes__select_core {}
/// `arel/nodes/select_statement_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__select_statement {}
/// `arel/nodes/sql_literal_test.rb`: 11 manifest rows, 0 `port`.
mod arel__nodes__sql_literal;
/// `arel/nodes/sum_test.rb`: 4 manifest rows, 2 `port`.
mod arel__nodes__sum;
/// `arel/nodes/table_alias_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__table_alias {}
/// `arel/nodes/true_test.rb`: 2 manifest rows, 0 `port`.
mod arel__nodes__true {}
/// `arel/nodes/unary_operation_test.rb`: 5 manifest rows, 0 `port`.
mod arel__nodes__unary_operation {}
/// `arel/nodes/update_statement_test.rb`: 3 manifest rows, 0 `port`.
mod arel__nodes__update_statement {}
/// `arel/nodes/window_test.rb`: 6 manifest rows, 0 `port`.
mod arel__nodes__window {}
/// `arel/select_manager_test.rb`: 113 manifest rows, 18 `port`.
mod arel__select_manager;
mod arel__select_manager_bx;
/// `arel/table_test.rb`: 25 manifest rows, 1 `port`.
mod arel__table;
/// `arel/update_manager_test.rb`: 16 manifest rows, 2 `port`.
mod arel__update_manager;
/// `arel/visitors/dispatch_contamination_test.rb`: 2 manifest rows, 0 `port`.
mod arel__visitors__dispatch_contamination {}
/// `arel/visitors/dot_test.rb`: 20 manifest rows, 0 `port`.
mod arel__visitors__dot;
/// `arel/visitors/mysql_test.rb`: 22 manifest rows, 0 `port`.
mod arel__visitors__mysql {}
/// `arel/visitors/postgres_test.rb`: 38 manifest rows, 14 `port`.
mod arel__visitors__postgres;
/// `arel/visitors/sqlite_test.rb`: 7 manifest rows, 5 `port`.
mod arel__visitors__sqlite;
/// `arel/visitors/to_sql_test.rb`: 131 manifest rows, 51 `port`.
mod arel__visitors__to_sql;
