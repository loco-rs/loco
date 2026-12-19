# bulkwrites — set-based writes (D1911)

Accounts, orders (belong to an account) and topics (counters). Fixed NOW 2026-03-01 12:00Z; the seed's
`updated_at` is 2026-01-01 so a stamp is visible. Every step prints the returned row counts and the table
afterwards.

| step | covers |
|---|---|
| B01 | `update_all` with a hash, an SQL expression (`balance = balance + 10`), both, and no match Cov: S.bulk.sizes, S.rows.empty |
| B02 | `update_all` with `order` + `limit`, and with `offset` (the rows are named by key in a subquery) Cov: S.page.boundaries |
| B03 | `update_all` through a join, and through a join with `order` + `limit` Cov: S.rel.fanout |
| B04 | `delete_all`: a filter, `order` + `limit`, a join, the whole table Cov: S.rows.empty, S.bulk.sizes |
| B05 | `update_counters`: add, take away, `touch: true`, a missing row Cov: S.null.heavy |
| B06 | `touch_all`: a relation, a given time, no match Cov: S.rows.empty, S.time.precision |
| B07 | the returned counts: a write that changes nothing still counts the rows it matched Cov: S.bulk.sizes |
| B08 | `update_all` leaves `updated_at` alone Cov: S.time.precision |

`update_all` is a bare `UPDATE`, as in Rails (`relation.rb:602-642`): it writes the listed columns and leaves
`updated_at` as it was (it moves a lock column, as Rails' hash form does). `.touch()` opts in to the stamp (queue 80,
D1911, which removed `.no_touch()` from `update_all`). No EXPECTED_DIFF.
