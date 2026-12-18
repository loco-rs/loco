# inventory — stock workload (KPI 16 maturity round, D1155)

Domain: warehouses, products (`lock_version`), stock_levels (PK `(warehouse_id, product_id)`,
`lock_version`, CHECK on_hand >= 0 and reserved <= on_hand), transfers and transfer_lines, an
append-only stock_moves ledger, reservations. Fixed NOW 2026-03-01 12:00Z. All loco steps typed.

| step | covers |
|---|---|
| W01-W02 | join + group_by + sum; decimal x cast quantity |
| W03-W08 | upsert with `col + excluded(col)`, CHECK rollback, reserve/release, transfers, multi-line rollback |
| W09 | correlated scalar sum vs on_hand reconciliation |
| W10-W12 | `abs` aggregates, running balance and rank windows, `having` vs cast column |
| W13 | left join counts, `missing` Cov: S.rows.empty, S.rel.fanout |
| W15 | keyset page with row-value `(a, b).gt(..)` (D1155) Cov: S.page.boundaries, S.key.composite2 |
| W16-W17 | `find_in_batches`, stale optimistic update |
| W18 | constraint error labels Cov: E.violation.unique, E.violation.fk, E.violation.check |
| W19-W20 | `delete_all` over `in_query`, `insert_many` |
| W21-W23 | LIKE escape / `ilike`, per-day `group_by(date)`, CASE sums |
| W24-W25 | eager `with`, `count_distinct`, `exists` |
