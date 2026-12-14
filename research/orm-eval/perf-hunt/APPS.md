# APPS unit: performance and size log (PERF-HUNT, started 2026-12-14)

Owns: `driver/postgres.rs`, `driver/copy.rs`, `pg_value.rs`, `render/`, `query.rs`, `query/`, `load.rs`, `expr.rs` (under `loco-orm/src/`).
Method: callgrind instruction counts (setup subtracted: a run with `BENCH_ITERS=0` is 75.2M Ir) plus wall time; wall-time ratios within 1.3x are ties.
Bench binary: `research/orm-eval/loco-orm` (`bench`), release + line tables, PG 16 local, `BENCH_ONLY=b2|b5 BENCH_ITERS=200`.
Src: M = measured, R = read only.

| # | Item | Where | Src | Before | After | Status |
|---|---|---|---|---|---|---|

