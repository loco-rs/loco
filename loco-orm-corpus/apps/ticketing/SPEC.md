# ticketing — event-seating workload (KPI 16 maturity round 2, D1109)

Harder than `library`: concurrency, polymorphic and through associations, JSON columns,
savepoints, upserts and window/aggregate queries. Written from the guide alone.

Tables: venues, sections, events (JSON `meta`, `lock_version`), seats (`unique(event, section,
row, number)`, status check), customers (nullable JSON `prefs`), orders, tickets (`unique(seat)`),
notes (polymorphic `noteable` over Event/Customer/Order), section_stats (`unique(event, section)`).
Fixed NOW 2026-03-01 12:00Z. 70 seats, 3 events, 6 customers.

| step | covers |
|---|---|
| T01 | group-by counts Cov: S.dup.values |
| T02 | `rank` / `dense_rank` windows |
| T03 | `sum` / `lag` windows |
| T04 | group + having + `avg_decimal` |
| T05 | morph notes: `is_a`, `eq`, `with` |
| T06 | `has_many as =` and `.any` |
| T07 | `through` associations |
| T08 | JSON replace; `Option<Json>` set / clear |
| T09 | upserts: duplicate-key collapse, counter add with `excluded` Cov: S.bulk.dup_in_batch |
| T10 | savepoints: losing claim rolled back, duplicate ticket absorbed Cov: C.savepoint.d1, E.violation.unique |
| T11 | 8 racers buy one seat Cov: C.conc.8, E.race.double_claim |
| T12 | 2 racers on one `lock_version` edit Cov: C.conc.2, E.race.stale |
| T13 | 8 racers on counter upserts Cov: C.conc.8, E.race.lost_update |
| T14 | reconciliation |
