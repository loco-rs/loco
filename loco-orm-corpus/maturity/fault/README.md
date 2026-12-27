# fault

The `fault` and `cancel` instrument of the maturity run (contract: `../INSTRUMENTS.md`,
checked by `../tools/check_instrument.py`). Run it through `../instruments/fault/run`.

| Source | Rows |
|---|---|
| `scenarios*.rs`, `proxy.rs` | `FLT.*` fault matrix: a TCP proxy cuts, delays or blackholes the connection; server-side timeouts, deadlock, serialization failure, read-only, schema change; constraint violations |
| `races.rs` | `race.*`: 2 and 8 tasks of one pool contend; per-kind invariant (one winner, no lost update, every claim once, no orphan) |
| `migrations.rs` | failed statement, concurrent runners, an interrupted runner |
| `cancel.rs` | `CAN.*`: the operation's future is dropped at every pending poll |
| `extras.rs` | `FLT.X.panic_in_tx_body`; `FLT.X.random_schedule.<dialect>` (seeded, 2..8 tasks over 1..3 race kinds, case index = schedule number); `FLT.X.rss.*` (streamed read of ~570 MiB and a 500k-row chunked bulk write must stay under `rss_ceiling_mib`) |

Determinism: a schedule is a function of `--seed` and its case index; `--replay` re-runs a
`cases/*.json` file. Postgres runs create their own databases and drop them on exit.
`--self-test` needs no database or network.
