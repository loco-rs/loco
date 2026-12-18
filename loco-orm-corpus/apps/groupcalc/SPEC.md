# groupcalc — grouped calculations (queue 88, D1922)

Fixed NOW 2026-03-01 12:00Z. Tables: `reps`, `customers` (rep, tier), `orders` (customer, status, channel, `amount_cents`, `qty`),
`items` (order, sku; several per order, so a join duplicates orders). A rep has many customers and, through them, many orders.
Amounts are integer cents: decimal averaging and SQLite's numeric affinity are not what this app is about.

| step | covers |
|---|---|
| W01 | `group(:status, :channel).count`: two grouping columns, ordered Cov: S.dup.values, S.null.heavy |
| W02 | `group(:customer_id).having(sum > N and count > 1)`: having with aggregates Cov: S.dup.values |
| W03 | `count` of distinct customers, statuses; `distinct.count(:customer_id)` |
| W04 | `sum` over a join that duplicates rows: plain, joined, `distinct` (Rails: `SUM(DISTINCT amount)`) Cov: S.rel.fanout, S.dup.values |
| W05 | group, then order by an aggregate (descending, tie by key), with a limit Cov: S.sort.ties, S.page.boundaries |
| W06 | calculations through `has_many :orders, through: :customers`: sum, count, per-rep group Cov: S.rel.fanout |
| W07 | `pluck` with group: key, count, max, min |
| W08 | grouped `minimum`/`maximum`/`sum` and `group(...).count` with a join and a filter |
