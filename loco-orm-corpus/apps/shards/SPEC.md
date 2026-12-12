# shards: connected_to shard and role swapping (queue 29, D1867)

`connects_to shards:` with a default shard and two others, `connected_to(shard:)`, `connected_to(role:, shard:)`,
nested swaps, `prohibit_shard_swapping`, `current_shard`, and writes landing on the right shard.
The default shard is the snapshot database. `run` creates two more fresh, per side: SQLite files `<path>.two` and
`<path>.three`; PostgreSQL schemas `shard_two` and `shard_three` of the same database. The `reading` role of every shard
is the same database (Rails `replica: true` with the same target).
Table `items(id, name, qty)` on every shard; the default shard holds apple 3 and pear 5, the others start empty.

| step | covers |
|---|---|
| H01 | `current_shard` default, inside `connected_to(shard:)`, after the block |
| H02 | writes land on the shard named; counts per shard |
| H03 | ids are per shard |
| H04 | nested shard swaps restore on the way out |
| H05 | `connected_to(role: :reading, shard:)` reads; a write raises ReadOnly |
| H06 | a role swap inside a shard swap keeps the shard |
| H07 | `prohibit_shard_swapping` refuses a swap, allows a role swap |
| H08 | unknown shard |
| H09 | a rolled-back transaction on one shard leaves the others alone |
| H10 | per-shard totals |
