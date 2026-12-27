# Querymethods corpus app (D1931)
Authors and books (the `ordering` data: NULLs in `rating` and `format`, `position` shuffled against `id`). Each step builds a relation with the query-modifying methods and returns the ids. Steps Q01..Q18 follow CONVENTIONS.

| step | covers |
|---|---|
| Q01, Q02 | `or` between relations with the same inner join, and with a left join and `IS NULL` |
| Q03 | `rewhere`: same column replaced, other column kept, both kept |
| Q04, Q05 | `reorder` and added orders; `reselect` against `select` |
| Q06, Q07 | `unscope(:where)`, `unscope(where: :col)`, `unscope(:order)`, `unscope(:limit)`; `only` and `except` |
| Q08 | `extending` (a module of relation methods; here a trait on the query) |
| Q09 | `excluding` / `without` of one, two, none, and on a narrowed relation |
| Q10 | `in_order_of` after a where and after an order |
| Q11, Q12 | `invert_where` over an AND, a NULL test, twice, and after an `or` |
| Q13, Q14 | `merge` replaces a condition on the same column; `and` |
| Q15 | `none` with `or`, and `count` Cov: S.in.empty |
| Q16, Q17 | `where.not` then `rewhere`; `unscope` of a column then a new where; `reorder` then `reverse_order`; `regroup` |
| Q18 | `or` between relations that differ in more than their conditions is refused |

Not mirrored: `invert_where` on a relation with no condition. Rails 8.1 writes `WHERE NOT ()`, which the database refuses (`StatementInvalid`); Loco leaves such a query as it is.
