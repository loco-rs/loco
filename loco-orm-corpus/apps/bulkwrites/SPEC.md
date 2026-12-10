# bulkwrites — set-based writes (D1911)

Accounts, orders (belong to an account) and topics (counters). Fixed NOW 2026-03-01 12:00Z; the seed's
`updated_at` is 2026-01-01 so a stamp is visible. Every step prints the returned row counts and the table
afterwards.

| step | covers |
|---|---|
| B01 | `update_all` with a hash, an SQL expression (`balance = balance + 10`), both, and no match |
| B02 | `update_all` with `order` + `limit`, and with `offset` (the rows are named by key in a subquery) |
| B03 | `update_all` through a join, and through a join with `order` + `limit` |
| B04 | `delete_all`: a filter, `order` + `limit`, a join, the whole table |
| B05 | `update_counters`: add, take away, `touch: true`, a missing row |
| B06 | `touch_all`: a relation, a given time, no match |
| B07 | the returned counts: a write that changes nothing still counts the rows it matched |
| B08 | `update_all` without `no_touch()` |

B01-B07 write with `.no_touch()`, the documented form of Rails' bare `UPDATE` (basics §5). B08 is the default:
Loco's `update_all` also sets `updated_at` (and moves a lock column), Rails' does not (`relation.rb:602-642`). B08
differs on SQLite and PostgreSQL, **pending queue 80** (ruling 16:08: `update_all` becomes a bare `UPDATE`, stamping opt-in `.touch()`, `.no_touch()` goes; no EXPECTED_DIFF); the final `topics` table
diff follows from it.
