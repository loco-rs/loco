# Implicit db resolution (D3822) overhead — measured on claude/orm-unit-core 9d314200f

Bench: `research/orm-eval/loco-orm/src/bin/scope_bench.rs` (release, multi-thread runtime with 4 workers,
pool of 32, bench.rs settings: SQLite WAL + synchronous NORMAL, local Postgres 16). Raw output:
`scope-overhead/scope-{sqlite,pg}.json`. "explicit" = `&db` / `db.transaction`; "scoped" = `&Current::get()?` inside
`db.scope(..)` / free `loco_orm::transaction`. There is no `.on(&db)` in the API, so explicit is the terminal's `&db`.
Run: `BENCH_PART=micro|e2e|glue|conc cargo run --release --bin scope_bench` (BENCH_BACKEND=postgres + BENCH_PG_URL for pg).

| case | explicit | scoped | delta |
|---|---|---|---|
| resolve, `&db` vs `Current::get()` in `db.scope` (median / p99, ns) | 0.4 / 0.7 | 17.5 / 30.0 | +17 ns, 0 allocs |
| resolve inside `transaction(..)` (Tx slot) | 0.4 / 0.7 | 17.5 / 32.1 | +17 ns, 0 allocs |
| resolve, process default | 0.4 / 0.7 | 44.6 / 81.7 | +44 ns, **1 alloc** |
| resolve, nested scope x3 | 0.4 / 0.7 | 17.5 / 30.5 | +17 ns, 0 allocs |
| b1 find, sqlite (ns/op) | 1757 | 1822 | +65 ns, +3.7% |
| b2 100 rows, sqlite | 39747 | 39374 | -373 ns, -0.9% |
| b3 create, sqlite | 18835 | 18307 | -528 ns, -2.8% |
| b4 update, sqlite | 7407 | 7527 | +121 ns, +1.6% |
| b5 includes 100x10, sqlite | 505643 | 511824 | +6181 ns, +1.2% |
| b1 find, pg | 55914 | 55423 | -491 ns, -0.9% |
| b2, pg | 141446 | 140745 | -701 ns, -0.5% |
| b3, pg | 123773 | 123420 | -352 ns, -0.3% |
| b4, pg | 111226 | 107479 | -3747 ns, -3.4% |
| b5, pg | 1110514 | 1107406 | -3108 ns, -0.3% |
| glue: `db.scope(handler)` around a trivial handler (ns/request) | 1.3 | 47.1 | +46 ns |
| glue: handler with one find, sqlite (3 more runs: +326, +265, +281 ns) | 1680 | 1978 | +298 ns, +17.7% |
| glue: handler with one find, pg | 53947 | 53628 | -319 ns, -0.6% |

Concurrency (find + update in a transaction, each task its own row; two interleaved runs per cell, ops/s, p50/p99 µs;
scoped = one `db.scope` per task, then the free `transaction(..)`; 0 errors in every cell):

| tasks | sqlite explicit | sqlite scoped | pg explicit | pg scoped |
|---|---|---|---|---|
| 1 | 5377 / 5329 ops/s; p50 178 p99 284 | 5236 / 5228; p50 181 p99 313 | 4922 / 4945; p50 193 p99 315 | 5140 / 4213; p50 187 p99 293 |
| 64 | 4913 / 5179; p50 6.7ms p99 136ms | 4795 / 5954; p50 6.8ms p99 136ms | 15786 / 17244; p50 3.8ms p99 8.4ms | 16107 / 17082; p50 3.9ms p99 7.3ms |
| 1024 | 5943 / 5904; p50 179ms p99 293ms | 4967 / 6518; p50 209ms p99 339ms | 16539 / 15416; p50 62ms p99 72ms | 15565 / 15145; p50 65ms p99 84ms |
| 10000 | 6648 / 5000; p50 2.3s p99 2.7s | 6088 / 6116; p50 2.4s p99 2.9s | 29997 / 23092; p50 330ms p99 449ms | 26402 / 25285; p50 393ms p99 554ms |

Run-to-run noise of the same mode is up to 25 % in the concurrent cells, larger than any scoped/explicit difference, and
the sign of the difference flips between the two runs. No contention shows: throughput does not fall with the task count
relative to explicit.

Verdict: the resolution costs about 17 ns per statement (0 allocations; 44 ns and one allocation on the process-default path)
and a `scope` wrap about 46 ns per request, which is below measurement noise on every end-to-end cell except one:
a handler that wraps `db.scope` per request around a single SQLite find costs a repeatable +265..326 ns (16-19 %) on a 1.7 µs
statement, a cost not explained by the 46 ns wrap plus 17 ns lookup (b1 with one scope open shows +65 ns), so it is negligible
on Postgres and for any statement over about 10 µs, and still to be explained for in-process SQLite point reads.

## After CORE item 7 (D3835, `25dd95d26`)

Same harness, same VM, merged `claude/orm-unit-core @ 25dd95d26` (`Db::scope` returns `impl Future`, `Current::db()`).
Raw data: `scope-overhead/scope-{sqlite,pg}-item7.json`.

| measure | before | after | target |
|---|---:|---:|---|
| process default lookup, median / p99 ns | 44.6 / 81.7 | 21.1 / 38.8 | |
| process default, allocations per op | 1 | **0** | 0: met |
| `db.scope` lookup, median ns | 17.5 | 17.0 | |
| trivial handler wrapped in `db.scope`, ns | +46 | +40..43 | |
| handler with one find, sqlite, `scope` + `Current::get()` over explicit (1.66 µs) | +265..326 ns | **+159..200 ns** (3 reruns: 177, 159, 200; one earlier run 166) | < 70: **not met** |
| handler with one find, PG | -0.6% | -1.1% (noise) | |

End to end (scoped vs explicit), sqlite b1-b5: +2.6%, -0.1%, +3.5%, +1.7%, -1.9%; PG b1-b5: -1.7, -2.0, -3.8, -0.8, -2.4 %
(inside the run-to-run noise on PG). Concurrency (1/64/1024/10k tasks): no errors, no contention; same-mode noise is still up to 25%.

The per-request SQLite cost fell by about 40% but is 2-3x the target. The harness measures `db.scope(handler)` plus
`&Current::get().unwrap()` inside it (the full pattern), so the number includes the 40 ns wrap and the 21 ns default
lookup is not part of it; CORE's paired numbers (scope(Current) +116..129 ns) are lower than mine by about 50 ns.
Both agree it is above 70 ns. Remaining suspects (not profiled yet): the extra allocation CORE reports for the scoped
path (9 vs 8 per find), and the future wrapper not inlining across the async boundary.

## Callgrind: scoped vs explicit SQLite find (CORE `25dd95d26`)

Driver: `src/bin/scope_cg.rs` (current-thread, `taskset -c 0`, Ir/op = (Ir@2001 − Ir@1)/2000).
Explicit `Post::find(id, db)` = 13,750 Ir/op; `db.scope(handler)` + `Current::get()` = 15,009 Ir/op: **+1,259 Ir (+9.2%)**.

| Source | Ir/op |
|---|---|
| two multi-KB memcpys of the handler future (`Db::scope` into `TaskLocalFuture`, and the caller into `scope()`'s argument), ≈328 each | +656 |
| per-scope `Arc<dyn DynExec>` alloc (9.3 vs 8.3 allocs/find), plus free and drop | ≈+100..150 |
| `Current::get` + `TaskLocalFuture` poll/drop glue | ≈+300 |

Removing the Arc alone (~10 ns) does not reach the <70 ns target; the future moves are about half the delta.
Per-function diffs are unreliable (inlining misattribution); the memcpy/alloc caller breakdown is the usable evidence.
