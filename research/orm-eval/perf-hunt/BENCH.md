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
