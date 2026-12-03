# Gaps found while pilot-porting (PP)

Rows left unported (or ported around a workaround) because loco-orm lacks a capability. loco-orm/src was not changed.

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| migrations | migration__command_recorder__test_invert_rename_table | an inverted op is described with the original target only (`rename_table old`); the inverse's arguments (new name, index columns, column types) are not observable | `Schema::recorded() -> Vec<RecordedOp { verb, args }>` with the inverse's arguments | §10.2 |
| migrations | migration__command_recorder__test_invert_add_index | same: `remove_index` inverse does not expose its columns | as above | §10.2 |
| migrations | migration__command_recorder__test_invert_change_table | same: L102 needs the inverted `remove_column`'s type (L107 portable alone) | as above | §10.2 |
| migrations | migration__change_table__test_change_changes_column | `change_table`'s TableBuilder has no `change` (nor `change_default` / `change_null`) | `TableBuilder::change(name, |c| ..)`, `change_default(name, from, to)`, `change_null(name, bool)` | §10.2 |
| migrations | migration__change_table__test_change_default_changes_column | as above | as above | §10.2 |
| migrations | migration__change_table__test_change_null_changes_column | as above | as above | §10.2 |
| migrations | migration__references_foreign_key__test_no_foreign_key_is_created_by_default | `references` always adds a foreign key; no opt-out (workaround: `big_integer(..).index()`) | `ReferenceBuilder::foreign_key(false)` | §10.3 |
| migrations | migration__index__test_add_index | index `length:` and `order:` options do not exist (ported without them) | `IndexBuilder::length(col, n)`, `IndexBuilder::desc(col)` | §10.3 |
| migrations | migrator__test_migrator_rollback | no `current_version`; ports derive it from `status()` | `Migrator::current_version() -> Result<i64>` | §10.4 |
| arel | arel__nodes__over__test_with_no_expression_should_use_empty_definition (+ 2 more `over_test`, `filter_test` over rows) | window functions: no `.over(..)` / `Window` in the query builder | `count_of(e).over(Window::new().order_by(..))`, `row_number()` | §3.1 |
| arel | arel__nodes__filter__test_filter_should_add_filter_to_expression | conditional aggregate `.filter(cond)` (`COUNT(x) FILTER (WHERE ..)`) not implemented | `count_of(e).filter(cond)` as specified | §3.1 |
| arel | arel__visitors__to_sql__test_the_to_sql_visitor_nodes_case_supports_simple_case_expressions (+ 5 `nodes_case_*` rows) | no `CASE` builder | `case().when(cond, e).otherwise(e)` as specified | §3.1 |
| arel | arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_concatenation | no `concat` / `\|\|` | `concat((a, b))` as specified | §3.1 |
| arel | arel__insert_manager__test_insert_inserts_null (+ 6 `insert_manager` rows) | every insert goes through `create`, which writes all columns and adds `RETURNING`; no plain multi/partial-column `INSERT` | `insert_many(rows)` without `RETURNING` | §6.2 |
| arel | arel__delete_manager__test_handles_limit_properly | `delete_all` on a query with `limit` is `Unsupported` (Rails: `WHERE id IN (SELECT id … LIMIT n)`) | render a limited/ordered bulk write as a keyed `IN (subquery)` | §6.6 |
| arel | arel__nodes__count__test_as_should_alias_the_count (+ `sum_test`, `over_test`, `filter_test` `as` rows) | no expression alias in a projection (`COUNT(x) AS foo`) | `count_of(e).alias("foo")` | §4.6 |
| arel | arel__attributes__math__test_count_should_be_compatible_with_math_operator_2 (+ 4 `_2` rows) | no bitwise operators `& \| ^ << >>` on integer expressions | `BitAnd`/`BitOr`/`BitXor`/`Shl`/`Shr` impls on integer `Expr` | §3.1 |
| arel | arel__visitors__to_sql__test_the_to_sql_visitor_nodes_isnotdistinctfrom_should_construct_a_valid_generic_sql_statement | no null-safe equality (`IS` / `IS NOT DISTINCT FROM`) | `col.is_not_distinct_from(v)` | §3.2 |
| arel (harness) | arel__select_manager__test_joins_joins_itself (+ most `select_manager` join/group/skip/lock rows) | Rails projects `*` or nothing (`SELECT FROM`); a typed query always lists its columns, and neither spelling is a closed §5.4 reason. No join row is portable for this reason alone | a `star-projection` equivalence reason, or `Query::select_all()` rendering `*` | PLAN §5.4 |
| arel (harness) | arel__attributes__attribute__test_sum_should_generate_the_proper_sql, arel__attributes__math__test_average_should_be_compatible_with_math_operator | `sum`/`avg` render `CAST(SUM(x) AS BIGINT)` / `CAST(AVG(x) AS DOUBLE PRECISION)` by design; not a closed §5.4 reason | a `result-type-cast` equivalence reason | §3.1, PLAN §5.4 |
| arel (harness) | arel__select_manager__test_with_should_support_basic_with, arel__visitors__to_sql__test_the_to_sql_visitor_nodes_with_handles_cte_nodes | CTE rows read `comments` / `bar`, absent from `arel_schema.sql`, and project `*` | add the tables to the FakeRecord schema; then `Query::cte` | §4.11 |
