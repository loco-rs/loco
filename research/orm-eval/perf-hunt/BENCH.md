# BENCH unit perf-hunt log

Every finding, kept or dropped. Machine: 4 vCPU Xeon 2.3GHz VM, SQLite pinned = `taskset -c 0`. µs/op, 3 passes, mean (min-max).

## P2+P3 timestamp fast path + borrowed text — KEPT (caa8f614)
- loco-orm/src/driver/sqlite.rs `parse_naive_fast`, `text_ref`, `get_timestamp`. Measured (callgrind + pinned runs).
- b2 302 -> 151, b5 4647 -> 2952.

## P4 baseline check — measured
Hypothesis: the raw contender drifted (row buffer, pragmas, acquire form).
- Found by reading: research/orm-eval/sqlx-raw/src/lib.rs `open_fresh` used sqlx defaults (row buffer 10, no loco pragmas) and `fetch_all(&pool)`; loco uses row buffer 50 and acquire + `&mut *c`.
- Tested via new knobs BENCH_RAW_TUNED=1 (loco's row buffer and pragmas) and BENCH_RAW_ACQUIRE=1 (loco's acquire form):

| variant | b1 | b2 | b3 | b4 | b5 |
|---|---|---|---|---|---|
| raw default | 14.3 | 154.8 (153-157) | 39.9 | 20.9 | 1848 (1805-1909) |
| raw tuned | 17.3 | 158.6 | 51.0 | 20.7 | 1786 |
| raw acquire | 14.8 | 162.0 | 41.0 | 21.2 | 1818 |
| raw tuned+acquire | 16.9 | 151.2 | 50.7 | 20.7 | 1826 |
| loco-orm | 6.5 | 146.8 | 31.1 | 19.8 | 3012 (2922-3101) |

- Verdict: settings drift is NOT the explanation. None of these knobs moves b2/b5. Row buffer 50 vs 10 made no difference; the tuned pragmas cost b3 (+11 µs) on raw. DROPPED as a cause.
- So raw b2 ~155 is the real number on this machine today. D226's 520 for raw is not reproduced here. Its raw contender is a different binary (loco-orm-bench/src/raw_sqlx.rs); not re-run in this unit.
- Futex (strace -f -c -e futex, BENCH_ONLY=b5, 1000 iters, pinned): raw default 240k calls, raw tuned+acq 230k, loco 225k. Roughly 225-240 per b5 op, about the same for all. This does NOT reproduce the earlier 380k vs 114k, which came from a different invocation. strace perturbs scheduling and slows the run, so futex counts under strace are not trustworthy as a loco-vs-raw delta. Status: inconclusive.
- b5 gap (loco 3012 vs raw 1800, 1.65x) is real and unexplained by settings. It is the target of the P1 spike.
- PG b3 (loco 131 vs sqlx 320 vs kpi17/bench-3.json ~315): NOT yet investigated. OPEN.

## P-futex: "3x futex count on b5" — NOT REPRODUCED, DROPPED
- Coordinator asked to chase loco's 380k vs raw 114k futex calls (my earlier one-off). Reran 3x each, `strace -f -c -e futex`, BENCH_ONLY=b5 BENCH_ITERS=1000, `taskset -c 0`, same binaries:
  loco-orm 225,279 / 225,973 / 225,310 calls (sys 3.2-3.5 s); sqlx-raw 238,604 / 237,426 / 236,259 calls (sys 6.9-7.3 s).
- Stable and equal: ~225-240 futex calls per b5 op for both. The earlier 380k/114k was a one-off that I cannot repeat; do not quote it.
- Code read, no extra worker trip found: `driver/slots.rs` `checkout_idle` (l.1000) takes the lease under one lock with no ping (test_before_acquire is false in exec.rs:258); `driver/sqlite.rs` `fetch` (l.415) is a single `fetch_all`. No lock_handle, PRAGMA or warning read on the read path. Read-only finding, no change needed.
- callgrind earlier: instruction counts equal after P2+P3 (loco 5.55G vs raw 5.62G on b5). So the pinned b5 gap (3012 vs 1800 µs) is not instructions and not futex count; it is wall time spent waiting. Cause not isolated.
- Unpinned SQLite, 3 passes (µs): loco b2 545/570/552, b5 5182/5573/5487; raw b2 1139/1025/1117, b5 15003/15337/14922. Unpinned, loco is 2-3x FASTER than raw on b2/b5; pinned, raw is 1.65x faster on b5. The sign flips with pinning, so the headline depends on pinning; the results page should show both.

## P1 spike: direct SQLite reads via `lock_handle()` — BLOCKED by a sqlx deadlock (not merged)
Code: `loco-orm-sqlite-ffi/src/direct.rs` (prepare/bind/step/copy on the caller's thread into owned cells, falls back to sqlx on any error; reads only; no statement cache yet) and `loco-orm-sqlite-ffi/examples/micro.rs`. NOT wired into `loco-orm` (that needs a `Row` change in CORE's `driver/mod.rs`, which I did not make). Clippy clean.

Measured (micro.rs, one SQLite connection, 1000-row table, 7 columns incl. 2 timestamps, `LIMIT 100`, 3 passes cut short by the hang below):
- 100-row read, pinned (`taskset -c 0`): sqlx `fetch_all` 184 µs/op; direct 54-64 µs/op (about 3x less). Unpinned direct: 87 µs/op.
- Point read (`WHERE id = ?`): direct 11.7-13.4 µs vs sqlx 7.6-9.7 µs pinned; 34.6 vs 31.8 unpinned. `lock_handle()` costs 2-3 thread handoffs per statement, so direct is WORSE for b1-type reads. Use only for multi-row reads.

BLOCKER, measured: **sqlx 0.9.1 `lock_handle()` deadlocks when called repeatedly.** `lock_handle().await; drop(h)` in a loop, no code of mine in the loop (`MODE=lockonly`):
- hangs within 50-500 iterations, on a multi-thread runtime and on a current_thread runtime, pinned and unpinned (most runs pinned).
- gdb on the hung process: every thread parked on a futex; `sqlx-sqlite-worker` in `futures_executor::block_on(GenericMutexLockFuture)` (the re-lock in `Command::UnlockDb`, worker.rs:365), runtime threads idle. Looks like a lost wake-up in sqlx's fair mutex hand-off (`unlock_db` joins `conn.lock()` with `send_async(UnlockDb)`).
- rate with 100 calls per process, 60 processes, 3 s timeout, unpinned: 3 of 60 hung (about 1 per 2000 calls). With 1 call per process: 0 of 150.
- So per-statement `lock_handle()` is not usable as a read path. It also means the existing `set_strict_strings` call (one `lock_handle` per new connection, in `driver/sqlite.rs`) carries a small hang risk per connection opened. Not measured in loco itself; 0/150 for a single call.

Verdict: P1 as specified (lock_handle per read) is NOT SAFE. The 3x gain on 100-row reads is real, but only reachable another way: open the read connections directly through `loco-orm-sqlite-ffi` (own `sqlite3*`, own pool slot, no sqlx worker) or hold one `LockedSqliteHandle` for the connection's lifetime. Both are larger designs; both would reverse D145 for reads. Not started.

## D-proposal P1: reads on our own SQLite connections (reverses D145 for reads) — SPIKE, NOT MERGED
Status: working in a spike worktree, delivered as three patches on this branch, all made against CORE `572636e0` merged with bench `652e2b3f` (apply cleanly there): `p1-direct-reads-mod.patch` (CORE's `driver/mod.rs`, 26 lines), `p1-direct-reads-sqlite.patch` (my `driver/sqlite.rs`) and `p1-direct-reads-tests.patch` (`loco-orm/tests/p1_direct_reads.rs`, `p1_direct_reads_taint.rs`). The mod and sqlite patches go together (`Handle`/`SRow` types). The ffi half (`loco-orm-sqlite-ffi::direct::ReadConn`, 8 tests) is already on this branch. Coordinator decides on merge.

### What it does
`Pool::fetch` / `fetch_waited` first call `Handle::try_direct`. It runs the SELECT on a `ReadConn` (own `sqlite3*`, `OPEN_READONLY|NOMUTEX`, statement cache of 128, `prepare/bind/step` on the caller's thread, cells copied into one `Rows` per query) and returns `Row`s backed by `SRow::Direct`. Anything else returns `None` and the unchanged sqlx path runs. `Conn::fetch` and `Tx::fetch` are untouched, so a read in a transaction or on an acquired connection still sees its own writes.

### Measured (spike worktree, same machine, 3 passes each, µs/op; the env switch used for that A/B has since been removed from the library)
| | pinned sqlx | pinned direct | unpinned sqlx | unpinned direct |
|---|---|---|---|---|
| b1 find_by_pk | 8.7-8.9 | 8.4-8.6 | 33.4-33.9 | 32.3-33.9 |
| b2 list 100 | 186-196 | 71-75 | 562-584 | 71-74 |
| b3 insert | 37-40 | 39-41 | 75-77 | 76-79 |
| b4 update | 26-29 | 26-27 | 58-63 | 60-61 |
| b5 eager 100 users + posts | 3780-3960 | 910-995 | 6240-6590 | 940-950 |
callgrind, b5 per op (60 vs 20 iterations, setup subtracted): 18.4M instructions on sqlx, 9.6M direct (1.9x fewer). Writes and single-row reads (b1) do not move: find_by_pk is a point read, so the sqlx hand-off is a small share of it. This machine was noisier than the earlier P4 runs (b1 ~8.7 now vs 6.5 then), so compare columns within this table only. ffi microbench, 100 rows: 181 µs sqlx vs 44 µs direct pinned, 516 vs 42 unpinned.
The b5 "nested eager load" is the two-level users->posts load; a deeper (3-level) include was not benchmarked separately.

### Settled points the coordinator asked for
- **WAL visibility.** A commit on the sqlx pool is visible to the next read on a `ReadConn` (each read ends with `sqlite3_reset`, so no stale read transaction is held): `read_conn.rs` `sees_committed_writes_immediately` (200 write/read rounds), `does_not_see_uncommitted_writes`, and a TRUNCATE checkpoint is not blocked by an idle reader. Only enabled when the file DB is in WAL (a configured non-WAL `journal_mode` turns it off).
- **Pool size / lifecycle.** Up to `min(max_connections, 8)` read connections, opened lazily, kept in an idle list until the pool value drops (Drop finalizes statements, then closes). When all are busy the read falls back to sqlx; a failed open marks the reader pool broken (sqlx from then on).
- **busy_timeout.** 10 ms on read connections; on any error (including busy) the statement reruns on sqlx, which reports the real error.
- **Per-connection setup.** foreign_keys=ON, mmap_size, cache_size match; config pragmas are applied only if on an allowlist of read-side pragmas, and any unknown pragma disables direct reads for that pool. `strict_strings` is applied through `sqlite3_db_config` on the ReadConn. loco registers no collations or functions, so there is nothing to mirror there.
- **Not mirrorable.** `configure_connection` takes no connection argument, so a hook that changes per-connection behaviour is invisible to read connections. A pool with `configure_connection` set now turns direct reads off (`ReadPool::for_config`), test `memory_non_wal_and_hooked_pools_keep_every_read_on_sqlx`. `ORM_REVERSE_UNORDERED_SELECTS=1` conformance (sqlite-rev) passes too.
- **Pool contracts kept (found by the suite, fixed).** First run failed 4 tests: `be_pool_stat`, `e_pool_exhausted`, `e_pool_closed`, `sqlite_closed_pool_is_typed`. Direct reads bypassed the slot pool, so a closed pool did not answer `PoolClosed` and an exhausted pool did not time out. `try_direct` now declines when the pool is closed, has waiters, has `busy >= size`, or has no connected slot yet (cold pool opens its slot through sqlx). The cost of that check is not visible: the numbers before and after adding it were within noise (b2 pinned 80-86 before, 71-75 after; b5 917-1048 before, 910-995 after). The gate now uses CORE's lock-free `SlotPool::gauge()`: `g.closed || g.waiting > 0 || g.connected == 0 || size.is_some_and(busy >= size)`.
- **Connection-local state (found by the suite, fixed).** `connection_pool__test_max_age` reads a TEMP table. A read connection cannot see TEMP tables or ATTACH, and a TEMP table can shadow a real one. Any non-read statement containing `temp`, `attach` or `detach` sets a process-wide flag that turns direct reads off for good (conservative; it can be narrowed).
- **Stays on sqlx:** writes, `WITH`, statements reading `last_insert_rowid`/`changes()`/`total_changes`, multi-statement text, and binds of types other than the plain ones (Numeric, arrays, Pg types).

### Suite results (spike worktree, direct reads ON by default, no RUSTC_BOOTSTRAP)
- `cargo test -j2 -p loco-orm --features sqlite --no-fail-fast` after merging CORE `572636e0` and switching to `gauge()`: **2777 passed, 0 failed** (includes the 7 new driver tests and 54 `kpi12_apps`). The 54 `kpi12_apps` failures in the earlier run were environmental: the test spawns corpus binaries from `<worktree>/target/debug/<app>` and my `CARGO_TARGET_DIR` pointed elsewhere (FileNotFoundError). Symlinking `<worktree>/target` to the real target dir fixed all 54; no baseline run was needed because the failure was a missing file, not a behaviour difference.
- New tests (`p1_direct_reads.rs`, 6; `p1_direct_reads_taint.rs`, 1): pool read takes its own connection (fd count), commit on the pool seen by the next direct read (200 rounds), tx sees its own writes and the pool does not until commit, `last_insert_rowid()`/`changes()` stay on sqlx, `:memory:`/non-WAL/hook pools never go direct, direct vs sqlx decode parity on 15 value shapes (int/real/text/blob/null/bool/datetime/json/typeof), TEMP-table shadowing. Mutation check: disabling the taint makes the taint test fail.
- `qr_pool_runtime`, `be_pool_stat`, `grp_in_m` rerun after the two fixes above: all pass (7, 10, 323).
- `loco-orm-conformance` `cargo test -j2 --no-fail-fast`: 8865 passed, 0 failed, plain and with `ORM_REVERSE_UNORDERED_SELECTS=1` (sqlite-rev), on the pre-merge spike with the hook gate, and again on the merged tree (CORE `572636e0` + `gauge()` gate): plain 8865 passed / 0 failed, sqlite-rev 8865 passed / 0 failed. (`-j2` because the default parallelism got `rustc` OOM-killed; one full-disk episode also lost a first attempt.)
- clippy `-D warnings` on `loco-orm` and `loco-orm-sqlite-ffi`, all targets: clean.

### Re-measured after the merge and `gauge()` gate (spike HEAD, 3 passes, µs/op, serial)
| | pinned sqlx | pinned direct | unpinned sqlx | unpinned direct |
|---|---|---|---|---|
| b2 list 100 | 185-202 | 77-83 | 583-600 | 74-83 |
| b5 eager | 3960-4126 | 978-986 | 6233-7291 | 941-1142 |
| b1 find_by_pk | 8.6-9.6 | 9.0-9.3 | 35.6-36.1 | 35.1-36.7 |
| b3 insert | 43-45 | 42-45 | 75-81 | 79-88 |
| b4 update | 24-26 | 24-25 | 58-64 | 60-65 |
The `gauge()` gate costs nothing visible (same as the `stat()` numbers above, within noise). Machine noise differs from the first table; compare within a table.

### Risks and gaps (not hidden)
1. A synchronous `step` runs on the runtime thread: about 0.44 µs/row, so a 100k-row read blocks a worker about 44 ms. `block_in_place` does not work on a current_thread runtime. Option: cap direct reads (e.g. fall back above N rows is impossible before stepping; use `LIMIT` knowledge or a row-count guard that stops and reruns on sqlx).
2. Pool statistics: a direct read does not count as a checkout, so `pool_status().busy`/checkout counters under-report reads on a warm pool.
3. Text-coercion parity is covered by `direct_and_sqlx_rows_decode_alike` (15 shapes), not by an exhaustive `atoi_prefix`/`atof_prefix` fuzz.
4. 3-level eager loads, `has_many through`, and a >100-row read are not measured on this path.
5. The A/B env knob is gone: direct reads and writes are always on where they apply, with sqlx as the fallback.
6. CORE's `install_strict_strings_hook` (sqlite3_auto_extension) will touch `loco-orm-sqlite-ffi/src/lib.rs`; `ReadConn` lives in `direct.rs` and sets strict strings per connection, so the two should merge without overlap, but a global auto-extension would also apply to ReadConn connections and make that call redundant.

## P13 / P14 (read-only judgment, not measured)
- **P13** (`driver/sqlite.rs:318-358`, `inline_limit`): one `String` plus one `Arc<str>` per LIMIT query on the sqlx path. Two allocations is ~0.1-0.3 µs by size; the cheapest op that carries a LIMIT in the bench (b2) takes 75-200 µs, so the share is under 0.5%. The direct path avoids the `Arc<str>` (`inline_limit_view` returns a borrowed view). Status: **not changed**; below the noise floor of every bench op (run-to-run spread on b2 is 5-10 µs), so it cannot be shown by a timing run and I did not try callgrind.
- **P14** (`driver/sqlite.rs:420-430`): `fetch_all` yields a `Vec<SqliteRow>` that is mapped into a second `Vec<Row>`. `into_iter().map().collect()` on a `Vec` is in-place when the sizes allow it; here `Row` is larger than `SqliteRow` so it reallocates once per query. That is one allocation and a 100-row memcpy. Status: **covered by P1** (the direct path builds the `Vec<Row>` once); still present on writes, in-transaction reads and `Conn` reads, where it is not worth a patch. Not measured separately.

## b3/b4 with and without hooks on zen-cerf (P9), measured

Tree: zen-cerf `7a0e04f3a` (includes P9 `0308f52aa`), P1 NOT applied. Release build, `-j2`.
Bench: `research/orm-eval/loco-orm` gained `HookedPost` (before_create/before_update only, P9 may skip BEGIN/COMMIT)
and `TxPost` (same plus a no-op `after_write`, which keeps the transaction: the no-skip control), both on the `posts`
table; keys `b3_insert_hooked`, `b4_update_hooked`, `b3_insert_hooked_tx`, `b4_update_hooked_tx`.
Method: `perf-hunt/b34-run.sh`, 3 passes, each value is the median of 5 runs (µs/op), table shows the median of the 3 passes
(raw per-pass values in the run dir). One process at a time. Pinned = `taskset -c 0`. Raw sqlx and old SeaORM (2.0.4)
use the existing binaries; they have no hook layer (raw sqlx has none; SeaORM's `ActiveModelBehavior` hooks are no-ops
and open no transaction), so they appear only in the plain rows. PG is a local PostgreSQL 16 on the same VM; PG numbers are
noisy (per-pass spread up to ±25%), SQLite spread is ≤10%.

| µs/op | SQLite pinned b3 | b4 | SQLite unpinned b3 | b4 | PG pinned b3 | b4 | PG unpinned b3 | b4 |
|---|---|---|---|---|---|---|---|---|
| loco-orm plain | 48 | 24 | 95 | 69 | 191 | 155 | 319 | 263 |
| loco-orm hooked (P9 skip) | 48 | 28 | 98 | 75 | 184 | 192 | 256 | 230 |
| loco-orm hooked + after_write (tx kept) | 67 | 42 | 165 | 144 | 392 | 320 | 446 | 418 |
| raw sqlx | 52 | 32 | 144 | 107 | 706 | 535 | 641 | 519 |
| SeaORM 2.0.4 | 302 | 97 | 486 | 205 | 844 | 721 | 691 | 674 |

Findings:
- P9 shows. A hooked model that qualifies for the skip costs the same as a plain one (SQLite b3 48 vs 48; b4 28 vs 24).
  Keeping the transaction costs 1.4x (pinned SQLite b3) to 2.1x (unpinned SQLite b4 144 vs 75) and about 1.7-2.0x on PG
  (b3 392 vs 184, b4 320 vs 192, pinned).
- Against raw sqlx loco-orm is at or below it on every row, hooked (skip) included. The tx-kept rows are above raw sqlx
  on SQLite unpinned b4 (144 vs 107) and below it on PG. Raw sqlx on PG here (706/535) is much slower than loco's:
  the open b3 PG mismatch from before still stands (raw sqlx uses `pool` per statement, same as the other PG rows;
  not investigated this run).
- PG hooked b4 (192) is above plain b4 (155) in the pinned rows although both skip a transaction; within PG noise
  (per-pass 192/192/235 vs 166/151/155), flagged as unexplained, not claimed as a regression.
- Patches: `p1-direct-reads-{mod,sqlite,tests}.patch` still apply cleanly (`git apply --check`) to `7a0e04f3a`. Not compiled there.

## PG b3/b4: why raw sqlx is 3x slower than loco-orm (answered, measured)

Checked: statement caching (both use sqlx's default persistent prepared statements; loco passes `statement_cache_capacity`),
pool size (32 both), RETURNING (both `INSERT ... RETURNING *`), pinning (same `taskset`), warm-up/timing (both median of 5 runs
of N ops after the 100x10 seed; the loop contains no prepare outside the first op). Two real differences found:

1. `test_before_acquire`: sqlx defaults to true (a ping round trip per acquire); loco-orm defaults to false
   (`exec.rs:258`). `BENCH_POOL_CHECK=off` already existed in `bench_pg`. Check off vs on (pinned, median of 3, µs/op):
   b1 135 vs 212, b3 561 vs 620, b4 501 vs 536; unpinned b3 420 vs 683. The previous results used the default (on).
2. sqlx's `Pool` acquire/release per statement. New diagnostic `BENCH_RAW_CONN=1` (`sqlx-raw/src/bin/bench_pg.rs`) checks
   one connection out once and runs b1/b3/b4 on `&mut *conn`. Pinned, check off, 3 runs: b1 68-72, b3 176/243/297, b4 150/198/201
   (unpinned b3 286-433, b4 216-292). loco-orm pinned in the same session: b1 63, b3 174, b4 166.

Conclusion: not a measurement artifact. loco-orm's own slot pool costs about what a held sqlx connection costs, while a
`fetch_one(&pool)` per op through sqlx's `Pool` costs 2-3x more on PG (per-op acquire plus the return-to-pool hand-off).
So the fair raw baselines for the page are (a) raw sqlx through the pool with `test_before_acquire(false)` (what an app
would write with the same setting loco ships) and (b) raw sqlx on a held connection (the floor). Both get reported; the old
"raw sqlx" PG column (check on) should be replaced. Under (b) loco-orm is within noise of raw (b3 174 vs 176-297), under (a)
loco is faster by the Pool overhead, not by doing less work. PG spread per run is large (b3 floor 176..297 pinned).

## Full matrix b1-b5 on zen-cerf 7a0e04f3a (P9 in, P1 not applied), measured

One session, same tree and machine as the b3/b4 section above; each cell is the median over 3 passes of the per-pass median of 5 runs, µs/op
(`b34-run.sh` plus `pgfair.sh`; raw per-pass JSON in the run dir). Pinned = `taskset -c 0`. Raw sqlx on PG is shown with the pool ping
on (old default, `sqon`) and off (`sqoff`, the fair pooled baseline agreed with the coordinator). The held-connection floor
(b1/b3/b4 only) is in the section above. SQLite raw sqlx is the plain `bench` binary (`fetch_all(&pool)` per op, no tuning knobs).

| µs/op | loco | raw sqlx | SeaORM 2.0.4 |
|---|---|---|---|
| SQLite pinned b1 / b2 / b3 / b4 / b5 | 8 / 177 / 48 / 24 / 4011 | 18 / 214 / 52 / 32 / 2451 | 32 / 313 / 302 / 97 / 4755 |
| SQLite unpinned b1 / b2 / b3 / b4 / b5 | 42 / 686 / 95 / 69 / 7025 | 99 / 1528 / 144 / 107 / 18106 | 124 / 763 / 486 / 205 / 7307 |
| PG pinned b1 / b2 / b3 / b4 / b5 | 65 / 180 / 191 / 155 / 2066 | on: 223 / 416 / 706 / 535 / 2078; off: 135 / 328 / 561 / 501 / 2291 | 278 / 540 / 844 / 721 / 3063 |
| PG unpinned b1 / b2 / b3 / b4 / b5 | 83 / 262 / 319 / 263 / 2136 | on: 197 / 420 / 641 / 519 / 2226; off: 119 / 331 / 420 / 355 / 2302 | 238 / 438 / 691 / 674 / 3290 |

Caveats, stated rather than smoothed over:
- loco's SQLite b5 pinned (4011) is 1.6x raw sqlx (2451): the known sqlx-worker-thread cost on the SQL path of the eager load; P1 (not applied)
  brings it to ~980. Unpinned the order flips (raw 18106): raw sqlx suffers the thread wake-up on every statement, loco batches less work per hop.
- Raw SQLite unpinned b2/b5 (1528/18106) look inflated; I did not re-run raw with `BENCH_RAW_TUNED`/`BENCH_RAW_ACQUIRE` this time,
  so do not publish raw SQLite unpinned b2/b5 without that re-run.
- PG per-pass spread is up to ±25%; ratios under ~1.2x on PG are inside the noise.

## Raw sqlx SQLite knobs (re-run, measured): the unpinned b2/b5 numbers are real

3 passes each, median µs/op, b1 / b2 / b3 / b4 / b5, zen-cerf tree, `perf-hunt/b34-rawsq.sh`:

| raw sqlx variant | pinned | unpinned |
|---|---|---|
| default (`fetch_all(&pool)`) | 20 / 208 / 58 / 32 / 2636 | 98 / 1519 / 153 / 115 / 19546 |
| `BENCH_RAW_ACQUIRE=1` (acquire, then `&mut *c`) | 20 / 230 / 64 / 31 / 2587 | 96 / 1551 / 161 / 112 / 18764 |
| `BENCH_RAW_TUNED=1` | 24 / 216 / 72 / 32 / 2467 | 100 / 1466 / 190 / 118 / 18539 |
| both | 23 / 245 / 84 / 36 / 2802 | 98 / 1526 / 196 / 117 / 18415 |

Neither knob moves the result. The unpinned raw b2 (~1500) and b5 (~19000) are therefore a stable property of sqlx's SQLite
driver here (every row batch crosses the worker thread, and unpinned each hop pays a cross-core wake-up), not an artefact of the
raw harness; the earlier "do not publish" caveat is withdrawn. The page must show pinned and unpinned together and say why they differ;
loco-orm's unpinned b2/b5 (686/7025) is lower; I did not measure why (the hop-count explanation is a hypothesis, not a result), only that raw is not mis-written.

## Broader ops (c1-c11): loco-orm vs Rails ActiveRecord vs raw sqlx vs SeaORM

Measured on zen-cerf `7a0e04f3a` (loco-orm built from that worktree, release), Intel Xeon 2.30GHz 4 vCPU VM,
PostgreSQL 16.15, Rails AR 8.1.4.1 on Ruby 3.3.6 **without YJIT** (no YJIT Ruby exists here: recorded gap, plain AR only),
sqlx 0.9.1, SeaORM 2.0.4. Values: microseconds per op, median of 3 passes of the per-pass median of 5 runs
(RUNS=5). One process at a time. "pinned" = `taskset -c 0`. PG raw sqlx uses a pool with `test_before_acquire(false)`.
Harness: `BENCH_MODE=extra` in `loco-orm/src/bin/bench.rs` and `activerecord/bench.rb`; `sqlx-raw/src/bin/bench_extra.rs`;
`sea-orm/src/bin/bench_extra.rs`. Raw data and `agg.py`: `/home/user/orm-bench-work/cx/` (not committed).

Schema/seed (identical SQL on every stack): the 100 users x 10 posts set, plus comments (3 per post for post id <= 1000),
20 tags, 2 taggings per post (id <= 1000), images (50 User, 50 Post, polymorphic), indexes on every FK and (imageable_type, imageable_id).

Ops: c1 users(limit 20) with posts with comments (asserts 600 comments); c2 posts(limit 100) with tags through taggings (200);
c3 polymorphic images(limit 100) with imageable; c4 users JOIN posts where votes>=5, distinct, limit 50; c5 insert_all 1000 posts
(per batch, only the insert is timed); c6 update_all votes=7 where user_id=5 (10 rows); c7 delete_all 100 rows (per batch, insert untimed);
c8 count votes>=5; c9 exists user_id=5; c10 pluck title limit 100; c11 find_by indexed email.

Caveats: c5/c7 are per batch, not per row. Raw sqlx and SeaORM have no polymorphic relation, so c3 is hand-written
(images, then users and posts by id list). SeaORM c5 uses `exec_without_returning`; its c9 is a select-id-limit-1. Rails c5 is
`insert_all` (one multi-row statement). SQLite unpinned numbers are dominated by cross-core wake-up between the async task and the
sqlx worker thread (Rails is synchronous, which is why it wins c10 unpinned). Single-box, so PG c7/c8 differences of a few tenths of a ms
are within run-to-run noise; I did not repeat them beyond the 3 passes. Why loco is faster than raw sqlx on some ops (e.g. c9) is not
investigated here: no mechanism claimed.


#### sqlite pinned  (us/op, median of 3 passes; n=passes ok)
| op | loco | Rails AR | raw sqlx | SeaORM | AR/loco |
|---|---|---|---|---|---|
| c1_nested_includes_3level | 2,224.7 | 13,880.4 | 1,778.7 | 2,930.2 | 6.2x |
| c2_has_many_through_includes | 866.9 | 7,657.1 | 806.6 | 807.1 | 8.8x |
| c3_polymorphic_includes | 383.0 | 2,995.6 | 427.9 | 411.1 | 7.8x |
| c4_scope_join | 200.0 | 678.1 | 217.0 | 235.1 | 3.4x |
| c5_insert_all_1k | 2,713.4 | 44,429.8 | 2,001.3 | 3,896.4 | 16.4x |
| c6_update_all | 11.7 | 111.2 | 22.6 | 33.8 | 9.5x |
| c7_delete_all_100 | 201.7 | 433.9 | 131.5 | 456.9 | 2.2x |
| c8_count | 47.0 | 134.3 | 47.3 | 57.9 | 2.9x |
| c9_exists | 8.9 | 116.5 | 18.9 | 32.2 | 13.0x |
| c10_pluck_100 | 78.2 | 174.2 | 79.7 | 99.4 | 2.2x |
| c11_find_by_indexed | 7.6 | 59.4 | 19.0 | 32.1 | 7.9x |

#### sqlite unpinned  (us/op, median of 3 passes; n=passes ok)
| op | loco | Rails AR | raw sqlx | SeaORM | AR/loco |
|---|---|---|---|---|---|
| c1_nested_includes_3level | 4,587.4 | 13,710.7 | 11,428.0 | 4,558.5 | 3.0x |
| c2_has_many_through_includes | 1,965.4 | 8,268.8 | 2,434.0 | 1,757.7 | 4.2x |
| c3_polymorphic_includes | 1,425.2 | 3,226.4 | 2,210.3 | 1,216.4 | 2.3x |
| c4_scope_join | 396.0 | 798.4 | 633.0 | 472.9 | 2.0x |
| c5_insert_all_1k | 3,777.3 | 47,618.4 | 2,378.3 | 4,201.0 | 12.6x |
| c6_update_all | 54.1 | 142.3 | 104.3 | 110.6 | 2.6x |
| c7_delete_all_100 | 268.1 | 457.9 | 299.9 | 571.0 | 1.7x |
| c8_count | 80.6 | 138.0 | 136.2 | 156.0 | 1.7x |
| c9_exists | 42.0 | 139.3 | 92.3 | 114.8 | 3.3x |
| c10_pluck_100 | 264.6 | 171.4 | 419.9 | 275.6 | 0.6x |
| c11_find_by_indexed | 49.0 | 66.5 | 96.8 | 126.3 | 1.4x |

#### pg pinned  (us/op, median of 3 passes; n=passes ok)
| op | loco | Rails AR | raw sqlx | SeaORM | AR/loco |
|---|---|---|---|---|---|
| c1_nested_includes_3level | 1,942.1 | 17,846.9 | 2,025.9 | 3,353.7 | 9.2x |
| c2_has_many_through_includes | 991.7 | 10,612.8 | 1,420.4 | 1,901.8 | 10.7x |
| c3_polymorphic_includes | 545.7 | 5,586.9 | 1,247.5 | 1,565.8 | 10.2x |
| c4_scope_join | 330.3 | 1,660.7 | 618.1 | 803.7 | 5.0x |
| c5_insert_all_1k | 12,420.4 | 75,194.6 | 10,963.8 | 16,620.0 | 6.1x |
| c6_update_all | 182.6 | 1,046.5 | 562.1 | 761.7 | 5.7x |
| c7_delete_all_100 | 2,445.6 | 3,479.1 | 4,729.8 | 2,701.8 | 1.4x |
| c8_count | 924.5 | 926.9 | 959.7 | 1,393.5 | 1.0x |
| c9_exists | 67.6 | 438.2 | 141.8 | 305.4 | 6.5x |
| c10_pluck_100 | 162.1 | 498.2 | 259.9 | 474.6 | 3.1x |
| c11_find_by_indexed | 77.6 | 211.1 | 137.6 | 318.0 | 2.7x |

#### pg unpinned  (us/op, median of 3 passes; n=passes ok)
| op | loco | Rails AR | raw sqlx | SeaORM | AR/loco |
|---|---|---|---|---|---|
| c1_nested_includes_3level | 2,172.7 | 18,675.8 | 2,178.1 | 3,740.1 | 8.6x |
| c2_has_many_through_includes | 1,529.5 | 10,773.6 | 1,508.7 | 2,004.8 | 7.0x |
| c3_polymorphic_includes | 1,261.0 | 5,537.1 | 1,284.2 | 1,810.9 | 4.4x |
| c4_scope_join | 586.4 | 1,640.4 | 737.7 | 859.4 | 2.8x |
| c5_insert_all_1k | 11,845.9 | 70,154.5 | 14,291.8 | 17,621.1 | 5.9x |
| c6_update_all | 364.8 | 1,027.1 | 349.0 | 699.0 | 2.8x |
| c7_delete_all_100 | 5,140.5 | 3,484.4 | 2,759.3 | 2,807.9 | 0.7x |
| c8_count | 1,205.2 | 1,166.2 | 978.2 | 1,650.6 | 1.0x |
| c9_exists | 107.9 | 473.3 | 114.3 | 376.7 | 4.4x |
| c10_pluck_100 | 201.2 | 403.5 | 199.8 | 462.3 | 2.0x |
| c11_find_by_indexed | 103.9 | 209.3 | 130.0 | 284.6 | 2.0x |

## PG c7 (delete_all_100) and SQLite c1/c5/c7: SQL capture (measured)

**PG c7, SQL sent.** `log_statement=all` on a fresh DB, loco (zen-cerf build) vs raw sqlx, over the whole `extra` run: 550 `DELETE FROM posts WHERE user_id = $1` on each side, and no BEGIN/COMMIT, no preceding SELECT and no per-row statements on either. Totals are equal for the update_all, count, exists-with-LIMIT, pluck, insert and delete statements (10000 UPDATE, 10000 COUNT, 5000 pluck, 1550 posts INSERT, 550 DELETE on both). The relation-loading ops (c1-c4) and the `users` lookups differ in shape and in per-statement counts between the stacks, which was not analysed further here. Loco's delete is one DELETE, pinned or not.

**PG c7, timing is bimodal and independent of stack and pinning.** Fresh DB per run, log off, 3 runs each (µs per 100 rows):
- loco unpinned 2293, 2218, 2456; loco pinned 4178, 5292, 2022
- raw unpinned 2600, 5650, 2673; raw pinned 4965, 2544, 2558

Both stacks land in either a ~2.0-2.7 ms mode or a ~4.2-5.7 ms mode, and the slow mode shows up for both. The earlier 5140 vs 2759 is one slow-mode sample vs one fast-mode sample. It is a Postgres-side effect (WAL flush/checkpoint/autovacuum timing around the delete), not loco's SQL. c7 on PG should not be read as a loco-vs-raw result.

**SQLite c1/c5/c7 pinned, syscall comparison** (`strace -f -c`, whole extra run, pinned): pwrite64 27.7k loco vs 27.6k raw, fsync 45 vs 47, fcntl (SQLite lock ops, one set per statement/transaction) 206k vs 205k. Same write volume, same commits, same statement count. The pinned gap on c1/c5/c7 is per-row CPU in the ORM layer, not extra statements or transactions.

Clippy (`--lib --bins -D warnings`): clean for loco-orm bench, sqlx-raw and sea-orm (one unused `mut` in `bench_pg.rs` fixed). `--all-targets` fails in older probe examples (`probes/m5.rs`, `p1t`) that predate this work.

## Callgrind: SQLite c1 (nested includes) and c5 (insert 1k), loco vs raw sqlx (measured)

Method: `valgrind --tool=callgrind` on the release `bench` / `bench_extra` binaries, `BENCH_MODE=extra BENCH_OPS_ONLY=<op> BENCH_OPS_RUNS=<R>`, R=1 and R=3.
Ir/op = (Ir(R=3) - Ir(R=1)) / (2 runs x iterations per run), which cancels setup and seeding. c1 = 400 iterations, c5 = 20 batches of 1000 rows.
c5's loop also builds the rows and does the untimed `delete_all`, on both sides. Callgrind counts instructions, not time.

| op | loco Ir/op | raw sqlx Ir/op | ratio |
|---|---|---|---|
| c1 (3-level nested include, 20 users / 600 comments) | 10.57 M | 12.55 M | 0.84x |
| c5 (insert 1000 rows, per batch) | 32.15 M | 21.58 M | 1.49x |

c1: loco executes fewer instructions than raw, so the pinned wall-clock gap on c1 is not instruction count.
Top loco self costs (Ir/op): libc malloc family ~3.0 M (_int_malloc 1.18 M, _int_free 0.68 M, malloc 0.49 M, consolidate 0.40 M, free 0.23 M), sqlite3VdbeExec 0.89 M, pthread mutex lock/unlock 0.76 M.
loco-orm functions only: driver/sqlite.rs timestamp decode `parse_naive_fast` + closure 0.36 M, `get_i64` 0.13 M, `text_ref`/`text`/`get_timestamp` 0.16 M; load.rs `Include::load_with` 0.15 M; macro output (`Comment::__found`, `Post::__from_row`) 0.08 M; `types::decode` 0.06 M.

c5: loco-orm functions (Ir/batch): write.rs `stored_row_into::<Post>` 1.02 M; driver/sqlite.rs `prepare` 0.38 M; render/dml.rs `insert_owned` 0.32 M; render/sql.rs `push_bind` 0.28 M and `bind_owned` 0.23 M; write.rs `InsertMany::statements` 0.25 M; `drop_glue<Bind>` 0.15 M; types.rs `truncate_micros` 0.12 M; write.rs `take_marks` retain 0.05 M; `ValidationErrors` drop 0.05 M.
Non-loco-orm: chrono `StrftimeItems::next` 2.24 M + `DelayedFormat::fmt` 2.04 M (= 4.3 M, 13% of the batch) from the timestamp bind in driver/sqlite.rs (`Bind::Timestamp` -> `format(TIMESTAMP_FORMAT).to_string()`), sqlite3VdbeExec 2.91 M, malloc family ~3.8 M.

### After: hand-written timestamp formatter + cheaper digit parse (driver/sqlite.rs)

Same method (R=3 minus R=1). `format_naive` replaces chrono `format(TIMESTAMP_FORMAT)` on the `Bind::Timestamp` / `Bind::NaiveDateTime` path, falling back to chrono outside year 0..=9999 and for leap-second nanos; the unit test `format_naive_matches_chrono` checks byte equality on edge cases.

| op | before | after | change |
|---|---|---|---|
| c1 | 10.57 M Ir/op | 10.34 M | -2.2% |
| c5 | 32.15 M Ir/batch | 26.40 M | -17.9% (raw sqlx: 21.58 M) |

## Full matrix on zen-cerf 2b6a53122 (P1 direct reads D3804, CORE d6c74af3, APPS A17, format_naive), measured

Script `perf-hunt/m2-run.sh`, raw per-pass JSON in `perf-hunt/m2-data/` (90 files). Each cell: median of 3 passes of the per-pass median of 5 runs, us/op.
One process at a time; pinned = `taskset -c 0`. Rails AR 8.1.4.1 without YJIT (recorded gap). Raw sqlx PG with the pool ping off (`sqoff`) and on (`sqon`) for b1-b5, off for c-ops.
Note: a first attempt had Postgres down (VM restart) and a second had three copies of the script running at once; both were discarded and the matrix re-run once, alone.

### b1-b5 (us/op)
| | loco | raw sqlx | SeaORM |
|---|---|---|---|
| SQLite pinned b1/b2/b3/b4/b5 | 7 / 58 / 39 / 28 / 768 | 15 / 162 / 47 / 27 / 2,220 | 27 / 326 / 218 / 82 / 4,289 |
| SQLite unpinned | 45 / 57 / 90 / 61 / 739 | 93 / 1,343 / 137 / 97 / 16,251 | 118 / 655 / 351 / 170 / 7,256 |
| PG pinned | 51 / 157 / 178 / 171 / 1,847 | off 94 / 283 / 244 / 187 / 1,743; on 167 / 324 / 345 / 316 / 1,901 | 213 / 448 / 406 / 376 / 2,906 |
| PG unpinned | 73 / 169 / 197 / 160 / 1,466 | off 101 / 244 / 230 / 198 / 1,811; on 159 / 315 / 310 / 279 / 1,791 | 202 / 332 / 420 / 381 / 3,097 |

### c1-c11 (us/op): loco | Rails AR | raw sqlx | SeaORM
| op | SQLite pinned | SQLite unpinned | PG pinned | PG unpinned |
|---|---|---|---|---|
| c1 nested includes | 703 / 11,547 / 1,964 / 2,250 | 482 / 11,602 / 9,583 / 4,091 | 1,501 / 15,474 / 1,529 / 2,652 | 1,623 / 14,077 / 1,415 / 2,688 |
| c2 has_many through | 267 / 6,615 / 468 / 624 | 258 / 6,374 / 2,268 / 1,614 | 740 / 9,668 / 1,056 / 1,497 | 854 / 7,866 / 981 / 1,469 |
| c3 polymorphic | 127 / 2,513 / 319 / 330 | 126 / 2,405 / 1,816 / 1,150 | 568 / 4,204 / 896 / 1,189 | 681 / 3,296 / 786 / 1,162 |
| c4 scope join | 104 / 555 / 144 / 168 | 106 / 417 / 521 / 411 | 347 / 1,153 / 451 / 506 | 329 / 1,291 / 440 / 537 |
| c5 insert 1k | 1,906 / 38,018 / 1,774 / 2,682 | 2,243 / 35,311 / 1,876 / 3,461 | 10,937 / 54,957 / 8,064 / 14,889 | 7,199 / 51,384 / 8,951 / 12,378 |
| c6 update_all | 10 / 116 / 18 / 19 | 43 / 92 / 91 / 95 | 154 / 541 / 259 / 397 | 142 / 506 / 209 / 339 |
| c7 delete_all 100 | 141 / 406 / 90 / 251 | 165 / 409 / 185 / 354 | 1,984 / 2,697 / 1,971 / 1,948 | 3,134 / 2,274 / 1,965 / 1,825 |
| c8 count | 23 / 99 / 34 / 43 | 24 / 91 / 108 / 139 | 795 / 1,169 / 685 / 1,025 | 790 / 1,136 / 643 / 1,119 |
| c9 exists | 3 / 99 / 14 / 22 | 2 / 92 / 82 / 104 | 69 / 314 / 92 / 189 | 78 / 246 / 104 / 214 |
| c10 pluck 100 | 25 / 138 / 56 / 77 | 18 / 130 / 375 / 254 | 116 / 335 / 181 / 306 | 141 / 261 / 176 / 294 |
| c11 find_by indexed | 6 / 46 / 16 / 22 | 4 / 47 / 96 / 122 | 64 / 156 / 94 / 199 | 86 / 140 / 109 / 194 |

PG c7 is bimodal (2-5 ms) on every stack (see the c7 section above), so do not read PG c7 differences as ORM cost. PG ratios under ~1.2x are inside run-to-run noise.

### Callgrind on this head (Ir per op, R=3 minus R=1)
| op | loco before P1 etc (earlier tree) | loco now | raw sqlx |
|---|---|---|---|
| c1 | 10.34 M | 5.83 M | 12.55 M |
| c5 (per 1000-row batch) | 26.40 M | 25.69 M | 21.58 M |

## c7 harness check (SQLite pinned, delete_all of 100 rows)

CORE measured loco 56–58 µs vs raw 57–59 µs with matched pragmas, against M2's 141 vs 90. The setups were compared:

- loco connects with WAL, synchronous=NORMAL, mmap_size=128 MiB, journal_size_limit=64 MiB, cache_size=2000 (driver Rails-8 defaults).
- raw sqlx (`open_fresh`) sets only WAL + synchronous=NORMAL unless `BENCH_RAW_TUNED=1`, which adds the other three plus foreign_keys and row_buffer_size. M2 ran raw **untuned**, so the pragmas did differ.
- The timed region and the untimed re-insert are identical in shape in both binaries (100 × [untimed insert 100 rows, timed delete]).

Interleaved rerun on a quiet machine (`c7-check.sh`: 3 rounds × 9 runs, taskset -c 0; median per round / pooled median, µs per 100-row delete):

| variant | round medians | pooled median | min |
|---|---|---|---|
| loco | 168.5 / 100.3 / 118.6 | 115 | 74 |
| raw default | 153.2 / 111.8 / 113.6 | 117 | 83 |
| raw tuned | 129.8 / 125.9 / 165.6 | 130 | 99 |

Within a round the samples are bimodal (about 75–100 vs 115–170 µs) and the modes overlap across all three variants; the round medians move 1.5× between rounds. This is consistent with a WAL checkpoint landing inside some timed windows. Result: no ORM-side difference at c7. The M2 141 vs 90 was noise plus the pragma gap, and should not be read as loco being slower. This run's absolute level (about 115 µs) is above CORE's 57 µs, so this VM was in a noisier state than theirs; a clean absolute number needs a checkpoint-controlled harness (not done).

## M3: full matrix on zen-cerf b59ec6886, raw sqlx SQLite tuned (BENCH_RAW_TUNED=1)

Same script as M2 (`m2-run.sh`, now exporting `BENCH_RAW_TUNED=1`; it affects raw sqlx SQLite only). 3 passes, each value is the median of the 3 per-pass medians (each of 5 runs), us/op; c5 per 1000-row batch, c7 per 100-row batch. Rails is without YJIT (recorded gap). Data: `m3-data/` (90 JSON, `table.md`). Loco bench built from `b59ec6886` (includes APPS A22 c5 fixes). Column order b1..b5 and c1..c11.

Caveats: the VM had restarted before this run (fresh boot, Postgres started by hand), and PG absolutes are lower than M2 (loco PG c1 1022 vs 1501, c5 6675 vs 10937). Compare stacks within one table, not across M2 and M3. PG per-pass spread is up to about 25%, so ratios under 1.2x are noise. c7 (SQLite and PG) is a noise-dominated tie (see the c7 check above). Unpinned SQLite raw c-ops collapse (e.g. c1 10.1 ms): this was also seen in M2. The raw bench uses a 32-connection pool on 4 vCPUs; I suspect contention there but did not isolate the cause.

```
### sqlite pinned b1-b5 (us/op)
loco [6.5, 57.6, 30.4, 18.7, 745.8]
raw [17.6, 156.6, 51.3, 22.5, 1835.1]
SeaORM [25.7, 230.7, 207.5, 82.5, 3875.3]
### sqlite pinned c1-c11 (us/op)
loco [494.3, 255.5, 125.8, 89.9, 1616.4, 9.9, 108.9, 23.3, 2.0, 17.6, 3.8]
Rails [9896.3, 5620.8, 2356.9, 442.4, 32139.7, 89.0, 387.0, 84.9, 82.9, 125.0, 43.6]
raw [1342.2, 432.5, 294.3, 148.6, 1609.4, 16.9, 110.8, 34.0, 13.6, 56.5, 14.8]
SeaORM [2157.7, 596.0, 321.8, 171.9, 2454.8, 19.0, 219.4, 41.0, 21.1, 70.0, 22.7]

### sqlite unpinned b1-b5 (us/op)
loco [38.3, 53.1, 78.7, 59.2, 718.9]
raw [98.7, 1344.0, 160.5, 105.0, 17126.7]
SeaORM [113.2, 618.5, 303.9, 161.7, 5683.7]
### sqlite unpinned c1-c11 (us/op)
loco [469.6, 250.1, 125.2, 103.8, 1851.5, 39.6, 157.8, 23.5, 2.1, 17.6, 3.8]
Rails [9780.8, 5722.0, 2234.9, 442.2, 31493.5, 84.2, 358.0, 84.6, 80.3, 118.7, 44.2]
raw [10147.7, 2232.9, 1910.1, 513.8, 1764.5, 92.0, 228.1, 120.2, 89.9, 384.5, 88.3]
SeaORM [3349.7, 1503.9, 1079.5, 376.6, 2675.5, 98.7, 278.7, 120.7, 96.5, 224.6, 102.0]

### pg pinned b1-b5 (us/op)
loco [56.2, 147.1, 130.2, 121.0, 1272.6]
raw [78.3, 222.2, 184.2, 159.7, 1383.1]
raw (ping on) [130.3, 252.7, 262.3, 212.0, 1483.6]
SeaORM [151.2, 306.5, 281.7, 261.1, 2085.7]
### pg pinned c1-c11 (us/op)
loco [1021.8, 630.9, 434.5, 223.8, 6675.2, 136.3, 1262.1, 498.3, 53.4, 104.8, 59.5]
Rails [11136.4, 6568.5, 2772.4, 833.5, 47741.7, 281.5, 1815.3, 954.5, 194.6, 229.8, 133.1]
raw [1048.0, 709.4, 569.9, 308.3, 6716.3, 185.9, 1395.8, 435.8, 75.7, 128.4, 79.4]
SeaORM [1919.7, 1095.1, 888.4, 382.7, 7962.3, 273.7, 3433.6, 859.9, 174.5, 228.5, 154.1]

### pg unpinned b1-b5 (us/op)
loco [69.7, 159.5, 141.5, 135.2, 1400.0]
raw [86.3, 213.2, 207.5, 177.9, 1384.8]
raw (ping on) [159.3, 291.1, 276.0, 253.9, 1440.6]
SeaORM [165.9, 291.0, 297.8, 276.0, 2169.4]
### pg unpinned c1-c11 (us/op)
loco [1105.5, 626.9, 475.8, 256.4, 6374.6, 138.3, 1263.7, 497.6, 66.0, 119.2, 75.1]
Rails [11302.3, 7030.6, 3051.6, 861.9, 44940.6, 296.2, 1891.6, 1030.6, 185.1, 234.5, 130.9]
raw [1096.4, 718.9, 621.3, 305.8, 6762.5, 179.4, 1443.9, 422.2, 86.1, 142.8, 94.2]
SeaORM [1922.1, 974.1, 948.2, 461.3, 11556.2, 335.5, 1696.2, 1018.7, 175.6, 240.4, 169.3]
```

## M4: unpinned raw SQLite collapse, and PG c8

Data: `m4-data/`, scripts `m4-run.sh`, `m4-runb.sh`. New env knob `BENCH_POOL_SIZE` (default 32).

### Pool sizes
loco 32, raw sqlx 32, SeaORM 32. They were already matched.

### Does the collapse go away with pool size? No.
SQLite unpinned c1, us/op, two rounds per size, raw tuned:

| pool | loco | raw sqlx | SeaORM |
|---|---|---|---|
| 1 | 488/464 | 10462/9854 | 3717/3479 |
| 2 | 483/450 | 9767/10366 | 3347/3421 |
| 4 | 457/456 | 10429/10321 | 3742/3333 |
| 8 | 443/465 | 8731/10127 | 3167/3406 |
| 32 | 465/456 | 10518/10012 | 3172/3196 |

### What it does depend on: core count
c1, 3 runs, us/op:

| cpus | loco | raw sqlx |
|---|---|---|
| `taskset -c 0` | 505/493/498 | 1424/1412/1365 |
| `taskset -c 0,1` | 493/460/509 | 9142/9662/9864 |
| `taskset -c 0-3` | 513/495/509 | 10918/9287/10280 |

Context switches for one c1 run (getrusage): loco 3566 voluntary, utime 0.12 s, stime 0.06 s;
raw 123503 voluntary, utime 1.38 s, stime 1.21 s. Threads: loco 6, raw 8.

Explanation (consistent with all the evidence, not isolated by a code change):
sqlx-sqlite runs each connection on its own worker thread and hands every statement across
threads. With one core the handoff is cheap; with two or more, each statement pays a futex
wakeup and cross-core latency. loco's FFI driver runs statements on the calling thread.
The pinned column is the fair like-for-like number; the unpinned raw column measures sqlx's
threading model, not a mistuned baseline.

### PG c8 (count), 5 passes, DB recreated per run, us/op
Isolated (only c8 run):
- pinned: loco 112,112,106,111,115 (median 112); raw 213,178,176,216,174 (178)
- unpinned: loco 127,125,122,123,116 (123); raw 223,219,193,231,229 (223)

Full c1-c11 sequence as in M3 (noisy, 193-899):
- pinned: loco 193,289,506,538,283 (289); raw 596,795,754,745,697 (745)
- unpinned: loco 830,770,613,507,899 (770); raw 894,834,815,838,808 (834)

M3's 498 vs 436 sits inside this noise.

Correction (checked afterwards): the M2/M3 raw PG c-ops were already run with `BENCH_POOL_CHECK=off`
(`m2-run.sh`, the `sq_pg` line), and the b-ops carry both `sqon` and `sqoff`. The ping-on raw c8 numbers
above (178/223 isolated) came from `m4-runb.sh`, which did not set the variable, so they are NOT the M3
setting. The ping-off isolated pinned raw c8 is 151 (149-160) vs loco 112. Existing M3 rows are therefore
already the fair pooled baseline; the held-connection floor exists for b1/b3/b4 only (`BENCH_RAW_CONN=1`).

## M5: PG held-connection floor (c1-c11 and b1-b5)

New: `BENCH_RAW_CONN=1` on `bench_extra` (PG) runs c1-c11 on one connection checked out once (no pool acquire per
statement); `bench_pg`'s held row now also has b2 and b5. Data `m5-data/`, script `m5-run.sh`. Zen-cerf loco binary
as in M3, 3 passes, median of per-pass medians, us/op, PG, pinned (`taskset -c 0`), fresh DB per run, raw pooled
with `BENCH_POOL_CHECK=off`.

| c-op | loco | raw pooled (ping off) | raw held (floor) |
|---|---|---|---|
| c1 nested includes | 1092 | 1085 | 874 |
| c2 has-many-through | 632 | 819 | 566 |
| c3 polymorphic | 450 | 577 | 408 |
| c4 scope join | 225 | 347 | 224 |
| c5 insert_all 1k | 9586 | 9881 | 9082 |
| c6 update_all | 131 | 189 | 129 |
| c7 delete_all 100 | 1303 | 1478 | 1297 |
| c8 count | 672 | 715 | 837 |
| c9 exists | 54.1 | 77.5 | 54.0 |
| c10 pluck 100 | 119 | 134 | 102 |
| c11 find by indexed | 62 | 81 | 57 |

Raw held b-ops (median of 3), pinned / unpinned: b1 53.5 / 65.2, b2 178 / 174, b3 129 / 150, b4 118 / 133, b5 1340 / 1204.

Reading: loco matches the held floor within noise on most c-ops (c4, c6, c7, c9); where the floor is clearly lower
(c1, c10) loco sits between floor and pooled raw. The c8 row (full sequence) is the noisy one seen in M4
(table bloat from c5/c7 dead tuples), so the held c8 above the others is sequence noise, not a real ordering.
Held rows are a diagnostic floor, not what an app written with a pool would do.

## M6: where does loco's PG c1 gap to the held-connection floor go?

Question: c1 is loco 1092 µs vs held raw 874 µs (M5). All numbers measured on
the 4-vCPU VM, pinned (`taskset -c 0`), fresh DB per run.

| check | loco | raw held | note |
|---|---|---|---|
| statements per iteration (PG log) | 3 | 3 | users `LIMIT $1`, posts `IN (..20)`, comments `IN (..)`; server time 0.005–0.05 ms each |
| sendto / recvfrom / epoll_wait / futex (strace -c, one run) | 1753 / 5371 / 2729 / 4012 | 1771 / 4941 / 2646 / 3529 | same round trips, same worker-thread handoff |
| client instructions per iteration (callgrind, run 3 minus run 1) | 3.97 M | 4.72 M | loco executes 16% fewer |
| `brk` calls (strace) | 649 | 14 | loco grows and trims the heap constantly |
| minor page faults, c1 run | 4.4k–13.9k | ~414 | |
| interleaved c1 median, 8 pairs (µs) | 1200 | 892 (pooled ping-off raw: 1216) | gap reproduces in isolation |

Where the time goes: strace -ttt on the client, time from the last response
bytes received to the next statement being sent (client-side work between round
trips):

| | loco | raw held |
|---|---|---|
| gaps (recv → next send) | 988 | 1026 |
| mean gap | 94.8 µs | 49.6 µs |
| total | 93.7 ms | 50.9 ms |
| gaps > 100 µs | 393 | 102 |

The ~43 ms difference over 200 iterations is about 215 µs per iteration, which
is the whole 220 µs gap. The server and the wire are identical; the extra time
is client-side between statements, and it lines up with the allocator
(`brk` shrink/grow cycles → page faults zeroing fresh pages), not with
instruction count (loco runs fewer instructions). Experiment:
`MALLOC_TRIM_THRESHOLD_=1073741824 MALLOC_TOP_PAD_=67108864` drops loco's minor
faults to ~460 and improves c1 by about 5–10% (e.g. 1002/1016/961/905/898 vs
1123/999/1085/1035/977), so the allocator churn is a part of it, not all of it.
Under strace the timings are inflated; treat the split as relative, not
absolute. The remainder is not isolated (candidates: cache-cold decode of the
large `IN` result buffers, larger transient allocations per row in
`driver::postgres::binary_cell`, which is loco's top self-cost at 507k
instructions per iteration, ~13% of its count).

Raw data: `m6-data/`.

### M6b: does holding one connection close the c1 gap? (coordinator's pool-acquire hypothesis)

Scratch bench (zen worktree, not in the pushed tree) with c1 run three ways on
the same loco build: `db` (pool), `db.acquire()` held Connection, `db.begin()`
open Transaction. PG, pinned, fresh DB per run, 5 samples each, µs/op.

| variant | run 1 | run 2 | run 3 |
|---|---|---|---|
| loco c1, pool | 1295 1282 1257 1400 1524 | 1263 1293 1262 1243 1492 | 1482 1379 1354 1274 1358 |
| loco c1, held Connection | 1352 1199 1422 1500 1414 | 1540 1507 1580 1564 1434 | 1453 1385 1266 1398 1384 |
| loco c1, open Transaction | 1571 1567 1350 1249 1186 | 1260 1379 1639 1601 1087 | 1127 1060 1100 991 1051 |
| raw sqlx, held (same runs) | 1214 1058 977 1150 1243 | 888 811 813 825 859 | 1017 1152 1115 1345 1480 |

Result: holding a Connection does not help (medians about 1300-1400 vs 1280-1350
for the pool); a Transaction is within noise. Pool acquire/release is not the
c1 gap. Pool acquires per op were not counted directly (no counter exposed
without editing driver/mod.rs); the held-connection run removes them
entirely, which is the stronger test.

### M6c: decode-buffer / allocation prototype (coordinator request) — dead end, no patch

Before writing a prototype, I counted allocations (callgrind, run 3 minus run 1,
per c1 iteration):

| | loco | raw held |
|---|---|---|
| `__rust_alloc` calls | 2236 | 2129 |

loco makes 5% more allocations than raw, not 2×. Callers of `__rust_alloc` in
loco, whole 3-run profile (1.37M calls): `driver::postgres::get_string` 626k (one
`to_owned` per text cell: the model's own `String`, inherent), sqlx
`DataRow::decode_body` 493k (inside sqlx, not loco code), `Include<comments>::load_with`
122k, `warn_unknown_oids` 18k, everything else < 17k each. `binary_cell` itself
does not allocate (it is a borrow of the row's bytes; its 507k instructions per
iteration are lookups). So there is no loco-side decode buffer to reuse or Vec to
pre-size that would remove a meaningful share of allocations; a patch would at
best shave a few percent of 2236 and could not explain a 220 µs gap.

What differs is the heap behaviour, not the allocation count: loco's frees reach
the top of the main arena and glibc trims it (649 `brk` vs 14), page-faulting the
memory back in on the next statement. That is allocator policy
(`M_TRIM_THRESHOLD` / `M_TOP_PAD`), which `loco-orm` cannot set under
`#![forbid(unsafe_code)]`; a process-level `MALLOC_TRIM_THRESHOLD_`/`MALLOC_TOP_PAD_`
or a different global allocator is the lever (measured 5–10% on c1 in M6). Result:
no `m6-decode.patch`; recorded as a dead end for library code. A fair, documented
bench option would be to report loco with and without the malloc env, flagged as
a deployment setting.

## M7: SQLite c5 / c7, where loco is at 1.0x of raw tuned (callgrind first, no code changed)

Ratios from M3 (pinned SQLite, loco / raw tuned): c5 1616/1609 = 1.00, c7 109/111 = 0.98, b4 18.7/22.5 = 0.83; every other op is at or below 0.7.
Callgrind, pinned, R=3 minus R=1, per run (c5 run = 10 batches of 1000 rows). Script `m7-data/cg.sh`.

| | loco | raw tuned |
|---|---|---|
| c5 Ir per run | 253.6 M | 228.9 M (+10.8% for loco) |
| c7 Ir per run | 245.6 M | 231.4 M (+6.1%) |

c7's profile is dominated by its untimed insert setup (100 rows re-inserted every iteration), so it is c5's insert path again, not the delete.

c5, where the extra ~25 M goes (self cost per run, Ir):
- `write::stored_row_into` 7.5 M, 30,000 calls (one per row), 31k allocations (CORE-owned write.rs; already one Vec per row).
- `driver::sqlite::format_naive` 4.6 M + `String::from_utf8_lossy` (Utf8Chunks) 4.1 M + 62,101 allocations: two timestamps per row formatted into a stack array, then copied through `from_utf8_lossy(..).into_owned()`. This is in `driver/sqlite.rs` (mine). Raw pays 5.8 M in chrono `Encode` + 4.3 M in `core::fmt::write` for the same job.
- `_int_malloc` 16.5 M vs 11.1 M (+5.4 M), `malloc_consolidate` 4.9 M vs 3.8 M: from the above plus sqlx's `String::encode` (94,303 allocations, shared by raw).
- SQLite itself (`sqlite3VdbeExec`, `BtreeIndexMoveto`, ...) is identical in both and is about 70% of the instructions: the remaining headroom is small.

Candidate in my file: build the 26-byte timestamp without `from_utf8_lossy` (ASCII, so a `String::with_capacity(26)` plus pushes, or `from_utf8` on the array): saves about 4 M Ir per run, about 1.6% of c5 (about 25 µs of 1616). It would not change the 1.0x tie outside noise. The bigger piece (`stored_row_into`, ~3%) is CORE's file.

## M8 — SQLite b4 (single-column update): loco-only instruction cost

Method: callgrind, pinned (`taskset -c 0`), `bench` serial binaries, raw sqlx with `BENCH_RAW_TUNED=1`; each run stops right after b4 (scratch-only `BENCH_B4_EXIT`, b4 run count from `BENCH_OPS_RUNS`). Cost of one b4 run (5,000 updates) = (R=3 − R=1) / 2. Scripts and per-function deltas: `m8-data/`.

| | instructions per b4 run | per update |
|---|---|---|
| loco-orm | 341.5M | 68.3k |
| raw sqlx (tuned) | 259.2M | 51.8k |

So loco executes **+32% more instructions** per update yet is 0.83x raw in wall time (pinned, M3). Wall time is dominated by what callgrind does not count: raw sqlx hands each statement to its worker thread through a flume channel and a futex, which on one core costs a context switch per statement; loco's direct driver has none.

Loco-only instruction cost (per 5,000 updates): `sqlite3VdbeExec` +13M, `memset` +22M, malloc/free family about +40M, `sqlite3VdbeMemGrow` 4.6M, mutex lock/unlock about +25M. Raw pays 56M more in `walFindFrame`, which loco does not pay.

Cause, from the call counts: `sqlite3BtreeOpen`, `pcache1Create` and `pcache1ResizeHash` rise by exactly 10,000 between R=1 and R=3 for loco (one per update) and not at all for raw. Loco's `update` is `UPDATE … SET votes = ? WHERE id = ? RETURNING <all columns>` (`write.rs`, `returning: column_names::<M>()`), which returns the refreshed record as Rails does; SQLite builds an ephemeral table for `RETURNING`. The raw benchmark writes with no `RETURNING` and returns nothing. This is an API difference (the record comes back), not an inefficiency, so no code change is proposed.

## M9 — compile time and binary size, corpus blog app, loco-orm vs SeaORM

Head measured: `claude/zen-cerf-rrf4oa` at `3d089230d`. The two apps are the corpus pair in `apps3/` that pass the same 22 SPEC tests: **B** `loco-seaorm/blog` (loco-rs 1.4 from crates.io, SeaORM 2.0.4) and **C2** `loco-orm-gen` (loco from the checkout, `loco-orm`, generated by `loco new` + generators). Copies were built in scratch dirs (C2's path dependency pointed at the zen-cerf worktree), Rust 1.98, `-j2`, one cargo job at a time, no compile cache, `--bin blog-cli`, own target dir removed before each app's first build. One run per cell (no repeats), so treat differences under about 10% as noise. Script and raw output: `m9-data/`.

"touch" = `touch src/models/posts.rs`, then rebuild. "clean" = the whole dependency tree plus the app (cold target dir). Dev = default dev profile (incremental); release = default release profile, no incremental.

| | B (SeaORM) | C2 (loco-orm) | C2 / B |
|---|---:|---:|---:|
| dev, clean | 108.7 s | 141.1 s | 1.30 |
| dev, touch one model | 2.07 s | 2.56 s | 1.24 |
| dev, no change | 0.27 s | 0.29 s | |
| release, clean | 328.1 s | 411.3 s | 1.25 |
| release, touch one model | 50.2 s | 102.6 s | 2.04 |
| dev binary | 71.7 MB | 87.0 MB | 1.21 |
| release binary | 34.9 MB | 40.5 MB | 1.16 |
| release binary, stripped | 26.0 MB | 30.7 MB | 1.18 |

Not like for like in three ways: the apps run different loco-rs versions (1.4 against the branch), C2's `Cargo.toml` enables the `macros` feature and pulls the branch's own dependencies, and the starters generate different amounts of code (B 1947 generated lines, C2 1667). The numbers compare the two complete apps, not the two ORMs alone. For the ORM alone, `loco-orm-bench/compile_time.py` (30 `#[model]` structs) is the cleaner measure.

## M10 — compile time by phase: 30-model crate, blog app IR, incremental invalidation

Data and scripts: `m10-data/`. Rust 1.98, `-j2`, deps prebuilt, only the model crate rebuilt; medians of 3.

30 models (same 9 columns, chain/hub relations) in one crate:

| | loco-orm | SeaORM 2.0 | ratio |
|---|---:|---:|---:|
| dev clean | 9.49 s | 4.14 s | 2.3x |
| dev, rename one field | 11.15 s | 1.82 s | 6.1x |
| release clean | 8.53 s | 9.09 s | 0.94x |
| release, rename one field | 8.58 s | 9.33 s | 0.92x |

Blog app, release, touch one model (`--timings`): C2 = lib 69.4 s + bin 31.4 s, dependencies 0 s. B = lib 27.6 s + bin 21.2 s. In the C2 lib, LLVM passes 33 s, codegen 32 s, thinLTO 31 s; proc-macro expansion 0.23 s, typeck 1.3 s.

Pre-optimisation LLVM IR of the app lib (`ll2.py`): C2 2.71M lines / 35,355 fns, B 1.23M lines / 17,873 fns. App code is the same size in both (188k lines). loco-orm 1.22M lines (45%) plus std generics instantiated over its types 357k (13%); sea-orm 139k (11%). Largest items in C2: `drop_glue` 280k lines x6,519, `load_with` 66k x8, `link_scoped_rows` 44k x8, `update_in_with` 38k x6, `delete_body` 38k x9, `all_joined` 24k x11. These are async functions instantiated once per model, plus their drop glue.

Dev incremental miss (30 models in one file), measured with `-Z time-passes`:
- `#[model]` expansion is deterministic, and a rename changes only the edited model's expansion. The same rebuild cost reproduces on the plain expanded source, so proc-macro spans are not the cause.
- Offset shifts (head comment, length-changing edit) re-run typeck, borrowck and coherence for every item in the same file. SeaORM does the same (1.6 s to 3.8 s). One file per model contains it.
- Renaming a per-column marker type (`pub struct score;` with Clone, Copy, TrivialClone, Debug impls) re-runs them for all models even with one file per model (2.0 s to 6.2-7.5 s). Renaming the `__names` enum, a trait, or changing a field type does not.
- Reason: the set of local types implementing a std trait is part of the `trait_impls_of` result and includes the type's name, so changing it invalidates typeck of every body using Clone or `==` and borrowck of every body (Copy). A synthetic crate reproduces it (300 structs deriving Clone/Copy, 3000 fns using `.clone()`: renaming one struct re-runs borrowck, 2.6 s; adding a struct with no impls does not).
- Not tested on the real macro: replacing per-column types with one generic `Col<M, const IDX>` whose impls live in loco-orm.

## M11 — b4 after the RETURNING-free record update (zen-cerf `565a7131c`)

Tree: `claude/zen-cerf-rrf4oa` at `565a7131c` ("update tests for RETURNING-free record update"; `f29f223a4` reads range columns back after an update), merged into this branch. Loco bench rebuilt from that tree (release, `-j2`, Rust 1.98); raw sqlx and SeaORM binaries unchanged from M3 (raw SQLite with `BENCH_RAW_TUNED=1`). The loco bench carries a scratch-only edit (`m11-data/scratch-bench.patch`: the b4 loop honours `BENCH_OPS_RUNS`, and `BENCH_B4_EXIT` stops after b4); it changes nothing when those variables are unset and is not committed. Data and scripts: `m11-data/`.

**Instructions, SQLite b4, callgrind, pinned (`taskset -c 0`).** Same method as M8: cost of one b4 run (5,000 updates) = (R=3 − R=1) / 2.

| | M8 (before) | M11 (after) | change |
|---|---:|---:|---:|
| loco-orm, per b4 run | 341.5M | 178.9M | −47.6% |
| loco-orm, per update | 68.3k | 35.8k | |
| raw sqlx (tuned), per b4 run | 259.2M | 252.2M | −2.7% (run to run) |
| raw sqlx, per update | 51.8k | 50.4k | |

Loco went from +32% to −29% against raw in instructions. The raw side did not change in code; its 3% difference is the spread between two callgrind runs. Top loco functions are now `walIndexAppend` 25.3M and `walChecksumBytes` 11.6M (both identical to raw, i.e. the SQLite write itself) then `sqlite3VdbeExec` 9.1M. `sqlite3VdbeExec`, `memset` and the malloc family no longer carry the per-update ephemeral-table cost that M8 attributed to `RETURNING`. Raw still pays `walFindFrame` 56.2M per run, which loco does not.

**Wall time, b3/b4, median of 3 per-pass medians (each of 5 runs), µs/op.** `m11-data/timing/` (36 JSON files). One process at a time. Same b34 script as M7/M9, `BENCH_RAW_TUNED=1`.

| | b3 pinned | b4 pinned | b3 unpinned | b4 unpinned |
|---|---:|---:|---:|---:|
| SQLite loco | 34.3 | 14.7 | 87.1 | 51.5 |
| SQLite raw (tuned) | 58.4 | 23.6 | 136.8 | 97.6 |
| SQLite SeaORM | 213.6 | 87.5 | 325.1 | 159.6 |
| PG loco | 131.7 | 114.8 | 151.4 | 128.5 |
| PG raw | 246.0 | 246.5 | 292.3 | 299.5 |
| PG SeaORM | 295.2 | 265.5 | 360.1 | 322.5 |

SQLite pinned b4: loco 14.7 vs 18.7 in M3 (−21%), ratio loco/raw 0.62 (M3: 0.83). Per-pass loco values 15.6, 14.7, 14.0. The b3 pinned loco value is unchanged within noise (34.3 vs 30.4 in M3, 3 passes 34.3 / 34.5 / 32.2).

PG pinned b4: loco 114.8 vs 121.0 in M3 (inside the up to 25% PG spread), so I cannot claim an improvement on PG from these runs. The raw PG number is 246.5 against 159.7 in M3, and SeaORM also rose, so the Postgres side of this VM is slower than in M3 (the cluster was restarted for this run, `pg_ctlcluster`, default config, fsync on) and absolutes are not comparable across M3 and M11. Within this run loco/raw is 0.47. A second pinned pass of 3 (`m11-data/pg-extra/`, loco then raw alternating, fresh databases) gave loco 124.4 / 145.9 / 98.2 and raw 202.4 / 233.3 / 174.8, ratio about 0.6 by medians (loco 124.4, raw 202.4). The PG ratio is therefore not stable between sessions, and I draw no PG conclusion from M11 beyond "no regression". I have not isolated why raw PG is slower after the restart.

## M12 — correction to M10 (edit rows): one file per model

The M10 harness (the "dev rename one field" row, loco 11.15 s vs SeaORM 1.82 s; also called M9 in some notes) put all 30 models in a single `lib.rs` per stack. A change early in a file shifts the spans of everything after it, so every item in that file is re-checked. The M10 edit rows therefore include that effect and overstate the cost of editing one model in a real project, for loco and SeaORM alike. The M10 numbers stay as they were; read them as the single-file case.

Re-measured with one file per model (`src/itemNN.rs`, same 30 models, same real `#[model]` macro for loco-orm). loco-orm tree is the merge of 565a7131c (no later commits that touch the macros). Edits are made to `item15.rs` only: a comment line added at the top, one added column (`i32`), and one renamed field. Each timed rebuild starts from a fully built unedited state; medians of 3, 2 cores (`-j2`), rustc 1.98, dependencies pre-built.

| edit to one model file | loco-orm dev | SeaORM dev | loco-orm release | SeaORM release |
|---|---:|---:|---:|---:|
| comment line added | 4.05 s | 1.41 s | 7.83 s | 8.41 s |
| column added | 9.81 s | 1.59 s | 7.54 s | 8.57 s |
| field renamed | 8.73 s | 1.47 s | 7.30 s | 8.41 s |

Clean dev build of the per-file loco crate: 10.7 s (single file: 9.5 s). So splitting into files helps loco's comment edit (11 s → 4 s), but a dev edit of one model still costs 3x (comment) to 6x (column) the SeaORM time, which is the M10 finding on incremental dev builds, now at a smaller size. Release edits are the same for both, with loco-orm slightly faster. SeaORM here is the plain expanded-derive crate in the same layout.

Data and scripts: `m12-data/` (`split.py` makes the per-file crates from the single-file ones, `run-pf.sh` is the measurement, `results-pf.tsv` has all runs).

## M15 — generic column type: edit-rebuild time on the 30-model crate

Change: `#[model]` emits one `Col<Model, Marker, GROUP, SLOT>` alias per plain
column instead of a column struct plus its trait impls, and one create-shape impl
per model (`SetAt<I>` for up to 32 required columns). Models with more than 32
required columns fall back to one setter impl per column. Non-plain columns
(decimal, normalize, secure_*, morph), relations and the serde/load machinery
still emit per-column impls.

Method: 30-model harness, dev profile, `-j2`, median of 3, one edit then
rebuild (`m15-data/run-edit.sh`). Cause of the old cost: any new impl block
anywhere in the crate makes rustc redo typeck/borrowck/coherence for the whole
crate; edits inside existing impls or fn bodies do not.

| edit | before (c4e63a042) | after | SeaORM 2.0 |
|---|---|---|---|
| change a comment | 3.66 s | 2.8–3.4 s | 1.53 s |
| add a column | 10.42 s | 3.0–3.8 s | 1.66 s |
| rename a column | 9.22 s | 2.9–3.6 s | 1.79 s |

An added plain column emits 0 new impl blocks. Expanded size is about 2,660
lines per model (was 3,506); the 500-line target is not met.

Runtime check (callgrind, SQLite, Ir per timed run = (R=3 − R=1)/2, pinned to
one core, old = f2a4aad09, `BENCH_RAW_TUNED=1`; raw logs in `m15-data/ir-gate/`):

| op | old | new | diff |
|---|---|---|---|
| b1 | 280,904,794 | 280,628,935 | −0.10% |
| b2 | 738,460,110 | 738,714,836 | +0.03% |
| b3 | 410,009,872 | 408,728,686 | −0.31% |
| b4 | 177,826,622 | 177,485,756 | −0.19% |
| b5 | 1,833,647,442 | 1,833,700,528 | +0.00% |
| c1 | 1,174,206,656 | 1,165,687,174 | −0.73% |
| c2 | 539,831,078 | 544,787,862 | +0.92% |
| c3 | 298,983,468 | 299,491,140 | +0.17% |
| c4 | 689,844,056 | 689,366,400 | −0.07% |
| c5 | 257,176,715 | 257,457,029 | +0.11% |
| c6 | 109,001,098 | 108,983,845 | −0.02% |
| c7 | 249,829,958 | 249,703,977 | −0.05% |
| c8 | 806,484,034 | 806,300,762 | −0.02% |
| c9 | 93,385,484 | 93,022,276 | −0.39% |
| c10 | 190,608,230 | 190,372,843 | −0.12% |
| c11 | 184,430,574 | 184,231,861 | −0.11% |
| c12 | 587,998,688 | 588,651,596 | +0.11% |

All 17 ops are within 1%. Not measured: the Postgres backend.

Diagnostics: rustc prints a generic column as `Col<Post, post::__names::votes, 0, 4>`.
Write guards name the column through `WriteOk<M, L>`. Two cases (`at_serialized_no_default`,
`be_range_string_needs_custom_type`) now print an extra E0277, and the bool unary
message prints the `Col<..>` form; both accepted. The conformance ui expected files
are not regenerated yet.

## Autocommit writes on their own connection

Single INSERT/UPDATE/DELETE (RETURNING included) outside a transaction run on a read-write
connection of the pool's own (cap 2, no busy wait). BUSY or any error falls back to sqlx, which
reruns the statement. Not used: transactions, `:memory:`, pools of one connection, non-WAL,
synchronous other than Normal/Off, or once a read has used `last_insert_rowid()`/`changes()`.

Median of 3 passes, µs/op, same machine (before = reads-only build; sea = SeaORM 2.0):

| scenario | pinned before→after | sea÷loco | unpinned before→after | sea÷loco |
|---|---|---|---|---|
| b3 insert (RETURNING) | 30.9→20.6 | 8.6 | 71.3→20.6 | 12.1 |
| b4 update one column | 13.8→8.0 | 9.6 | 47.7→8.2 | 16.7 |
| c6 update all | 10.9→4.7 | 4.1 | 36.8→4.7 | 17.0 |
| c7 delete 100 | 115.6→102.2 | 1.9 | 151.1→108.8 | 2.2 |
| c5 insert 1k | 1802→1379 | 1.5 | 1688→1387 | 1.8 |
| b5 eager 100 | 727→629 | 6.3 | 716→617 | 8.3 |

Writes now sit at 1.2–1.3x the C-API floor (b3, b4, c6).

## Read path: statement-state scan — patch superseded
- `read-state-scan.patch` rewrote `reads_connection_state` in `loco-orm/src/driver/sqlite.rs` as a single pass over the SQL bytes (first-letter filter, then three needles `last_insert_rowid`, `changes(`, `total_changes`). That function no longer exists.
- Today the direct path in `driver/sqlite.rs` (`Pool::direct`, l.1553) runs the statement on a pooled `ReadConn` and takes the result of the scan from `conn.take_seen()` (`SEEN_CONNECTION`, `SEEN_SESSION` bits). A statement that names connection state is refused before it runs; the process-wide `CONNECTION_STATE` / `SESSION_STATE` flags are then set and later statements stay on sqlx.
- The patch is kept only as a record of the one-pass idea. Do not apply it: it targets a function that is gone, and the per-statement scan cost now sits in the `ReadConn` prepare step, which is cached (statement cache of 128).
- Read-only note; no code change and no new measurement in this entry.
