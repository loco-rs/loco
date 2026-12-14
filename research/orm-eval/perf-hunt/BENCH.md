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
