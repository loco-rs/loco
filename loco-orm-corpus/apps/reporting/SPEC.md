# Corpus app: reporting (XF, D1837)

Cov: heavy querying on both dialects. Customers, orders, order items. Subqueries in where (IN, NOT IN, EXISTS, NOT EXISTS) and in from; `or`, `and`, `not` and `merge` of relations; distinct and count distinct; group/having; aggregates over a join; `find_each`, `find_in_batches`, `in_batches` order and boundaries; pluck through joins; pagination. Every step is portable. Order: total in every list (each ends in a unique key).

## Steps
| id | what |
|---|---|
| RP01 | customers with an order over 200 (IN subquery) Cov: S.in.empty |
| RP02 | customers with no order (NOT IN subquery) Cov: S.null.in_predicate, S.in.empty |
| RP03 | customers with a shipped order (EXISTS) and without one (NOT EXISTS) |
| RP04 | orders read from a subquery (FROM) |
| RP05 | `or` of two relations |
| RP06 | `not` of an `and`; two `not` forms |
| RP07 | `merge`: later condition on the same column wins; rewhere |
| RP08 | distinct and count distinct Cov: S.dup.values |
| RP09 | group by customer having sum and count |
| RP10 | min/max/sum/avg per status; item revenue through a join |
| RP11 | `find_each` order and batch sizes Cov: S.page.boundaries |
| RP12 | `in_batches` with start and finish; descending Cov: S.page.boundaries |
| RP13 | pluck through a join |
| RP14 | revenue per region: two joins, group, having |
| RP15 | IN subquery over a grouped having subquery, combined with `or` |
| RP16 | pagination (limit/offset/reverse_order, first/last) and tallies Cov: S.page.boundaries |
