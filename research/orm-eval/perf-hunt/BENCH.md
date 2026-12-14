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
