# calcx3: calculations, third round (D2117)

Same tables and rows as `calcs` (products, orders, line_items). Complements `calcs`, `aggregatesx`, `groupcalc` (D1883).

| step | covers |
|---|---|
| E01 | calculations through an association of a record: count, sum, maximum, average, ids; an empty association Cov: S.rows.empty, S.rel.fanout |
| E02 | a join that duplicates rows: count, `count(:all)`, distinct count, `count(col)`, over a filter on the joined table Cov: S.rel.fanout, S.dup.values |
| E03 | `eager_load` and a calculation: Rails counts distinct parent keys; with a filter, a limit, `ids` Cov: S.rel.fanout, S.page.boundaries |
| E04 | group, having, order by the aggregate, limit; order by `count` then key; group with `limit` and `offset` Cov: S.sort.ties, S.page.boundaries |
| E05 | every calculation, grouped count, pluck and ids over an empty set (types of nil and 0) Cov: S.rows.empty, S.null.all |
| E06 | `count(:all)` against `count(col)` over a left join with NULLs Cov: S.null.heavy, S.rel.fanout |

Built (D2117): `Grouped::offset` (Rails `group(..).offset(n)`).
Result: 6 steps, 0 differences on SQLite and PostgreSQL.
