# APPS unit: performance and size log (PERF-HUNT, started 2026-12-14)

Owns: `driver/postgres.rs`, `driver/copy.rs`, `pg_value.rs`, `render/`, `query.rs`, `query/`, `load.rs`, `expr.rs` (under `loco-orm/src/`).
Method: callgrind instruction counts (setup subtracted: a run with `BENCH_ITERS=0` is 75.2M Ir) plus wall time; wall-time ratios within 1.3x are ties.
Bench binary: `research/orm-eval/loco-orm` (`bench`), release + line tables, PG 16 local, `BENCH_ONLY=b2|b5 BENCH_ITERS=200`.
Src: M = measured, R = read only.

| # | Item | Where | Src | Before | After | Status |
|---|---|---|---|---|---|---|

| A1 | PG read decode: `get_i64`/`get_string`/`get_timestamp` decoded the binary cell by sqlx `try_get` (type-compat check `PgType::eq_impl` 3.7%, `PgTypeInfo` drop 1.7%, `try_oid` 1.6%, chrono `add_days`) | `driver/postgres.rs` `binary_cell`, `get_i64`, `get_string`, `get_timestamp` | M (callgrind b2/b5 on PG) | b2 0.71M Ir/op, b5 7.96M Ir/op | b2 0.54M (-23%), b5 6.17M (-22%) | kept; falls back to sqlx for non-binary or other types. Tests (PG+SQLite) pass, clippy/fmt clean. Not 10x: remaining cost is sqlx DataRow parse, async stream, malloc, per-cell `String`. |
| A1b (P18) | A1's claim "tests pass" rested on truncated output; redone. Full `cargo test -p loco-orm --no-fail-fast`, output in files, summed over every `test result:` line: **PG** (`ORM_PG_URL` set) 56 binaries, 2710 passed, 54 failed, 19 ignored; **SQLite only** (`ORM_PG_URL` unset) 56 binaries, 2710 passed, 54 failed, 19 ignored. All 54 failures are `kpi12_apps` `app_*` (it runs the Ruby ActiveRecord side; `bundle` cannot find pg/bcrypt/bigdecimal/drb/json/uri/prism gems in this container, so `ar: None`). Environmental, not caused by the decode change, but NOT a pass: those 54 are unverified here. | `tests/kpi12_apps.rs` | M | - | - | open: gems missing, 54 unverified |
| A1c (P18) | Edge cases of the binary decode vs sqlx, new in-file tests (`driver::postgres::tests`, PG only, skipped without `ORM_PG_URL`): int2/int4/int8 into i64 incl. MIN/MAX/NULL, non-integer still errors; timestamp vs timestamptz incl. NULL, pre-1970, before chrono range; `infinity`/`-infinity` (fast path declines, result equals sqlx's: same Ok/Err); text/varchar/char/NULL/empty; non-UTF8 client encoding (`SET client_encoding='LATIN1'`: falls back to sqlx, same result); text-format (simple-protocol) rows decline `binary_cell`. Finding: sqlx alone rejects int4 as i64, the retry-as-i32 widening is Loco's, kept. Client encoding is UTF8 from sqlx's startup packet. | `driver/postgres.rs` tests | M | 0 tests | 5 pass | kept |
