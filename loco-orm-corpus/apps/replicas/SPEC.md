# replicas — reading and writing roles against one database (D1853)

Fixed NOW 2026-03-01 12:00Z. One table `items` (`name` unique, `qty`), seeded apple 3, pear 5, plum 7.
Rails: `connects_to database: { writing: db, reading: db (replica: true) }`, `connected_to(role:)`,
`while_preventing_writes`. Loco: `Registry::connect` over a `Db` with `replica_url` (the same URL),
`Registry::route(base, &Scope)`. A reading role is a second pool on the same database, so a write
made through the writing role is seen at once (no lag). Error label `read_only` is `ReadOnlyError`.

| step | covers |
|---|---|
| R01-R02 | write then read through the other role; reads through the reading role |
| R03-R06 | create, update, delete, update_all, delete_all through the reading role: `read_only`, nothing stored |
| R07 | raw `INSERT` through the reading role raises; `SELECT` and `EXPLAIN` run Cov: C.replica, E.read_only_write |
| R08-R09 | reading outer / writing inner, writing outer / reading inner (and the outer restored) |
| R10 | `while_preventing_writes`, nested `(false)` Cov: E.read_only_write |
| R11 | a transaction under the reading role: a write raises, nothing stored Cov: C.replica, C.tx, E.read_only_write |
| R12-R13 | aggregates through the reading role; a committed transaction is seen |
| R14 | role and `preventing_writes` of each executor Cov: C.replica |
| R15-R17 | missing rows, `save` of a new record, `find_or_create_by` through the reading role |
| R18 | the table at the end |

Result: 18 steps, 0 differences on SQLite and PostgreSQL. Fixed: a read sent with `execute` through a
reading-role executor was `ReadOnly` (the replica executor refuses every `execute`); `Routed::__execute`
now runs a read statement on the replica pool; `tests/xc_routed_reads.rs`.
