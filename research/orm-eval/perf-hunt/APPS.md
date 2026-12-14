# APPS unit: performance and size log (PERF-HUNT, started 2026-12-14)

Owns: `driver/postgres.rs`, `driver/copy.rs`, `pg_value.rs`, `render/`, `query.rs`, `query/`, `load.rs`, `expr.rs` (under `loco-orm/src/`).
Method: callgrind instruction counts (setup subtracted: a run with `BENCH_ITERS=0` is 75.2M Ir) plus wall time; wall-time ratios within 1.3x are ties.
Bench binary: `research/orm-eval/loco-orm` (`bench`), release + line tables, PG 16 local, `BENCH_ONLY=b2|b5 BENCH_ITERS=200`.
Src: M = measured, R = read only.

| # | Item | Where | Src | Before | After | Status |
|---|---|---|---|---|---|---|

| A1 | PG read decode: `get_i64`/`get_string`/`get_timestamp` decoded the binary cell by sqlx `try_get` (type-compat check `PgType::eq_impl` 3.7%, `PgTypeInfo` drop 1.7%, `try_oid` 1.6%, chrono `add_days`) | `driver/postgres.rs` `binary_cell`, `get_i64`, `get_string`, `get_timestamp` | M (callgrind b2/b5 on PG) | b2 0.71M Ir/op, b5 7.96M Ir/op | b2 0.54M (-23%), b5 6.17M (-22%) | kept; falls back to sqlx for non-binary or other types. Tests (PG+SQLite) pass, clippy/fmt clean. Not 10x: remaining cost is sqlx DataRow parse, async stream, malloc, per-cell `String`. |
