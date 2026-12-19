# Advquery corpus app (D1862)
Departments and twelve employees in a management tree. Steps Q01..Q18 follow CONVENTIONS; one database per side, read-only.

| step | covers |
|---|---|
| Q01 | `with(rich: ..)` joined to the model (a common table expression) Cov: S.rel.fanout |
| Q02 | subqueries in `where`: `IN` and `NOT IN` Cov: S.in.null_member, S.null.in_predicate |
| Q03 | a subquery in `from`, then grouped (`sum`, `count`) Cov: S.dup.values |
| Q04, Q05 | `with_recursive`: the whole management tree with depths, and the subtree of one node |
| Q06 to Q08 | `group(:a, :b).count` (array keys), `having`, grouped `sum` / `maximum` / `minimum`, a boolean in the group key |
| Q09 to Q11 | `pluck` of several columns, `pick`, `ids`, `distinct.pluck` |
| Q12 to Q16 | `find_each`, `find_in_batches` in key order, `order: :desc`, a custom `cursor: [:dept_id, :id]`, `start:` / `finish:` with a descending order, `in_batches(of:)` over a filtered relation |
| Q17 | the shape of `explain`: the `EXPLAIN for: ` header, the statement, the number of plan lines (costs are not compared) |
| Q18 | a grouped subquery with `having` in `where` Cov: S.dup.values |

Loco's typed forms: `Query::<Cte>::cte(select)` with `with_cte`, `recursive_cte(anchor, step)`, `in_query` / `not_in_query`, `from_query`, `group_by((a, b))` with `having`, `select` tuples, `ids`, `in_batches(n).cursor(..).start(..).finish(..).order(..)`.
