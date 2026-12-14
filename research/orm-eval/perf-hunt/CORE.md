# CORE perf and size log

Unit CORE, branch `claude/orm-unit-core`. Files: `write.rs`, `write/`, `exec.rs`,
`exec/instrument.rs`, `types.rs`, `driver/slots.rs`, `driver/mod.rs`.
Columns follow `research/orm-eval/PERF-HUNT.md`. Src: M = measured (callgrind or bench),
R = read only. Wall-time ratios within 1.3x are ties.

## Baseline (merge of zen-cerf 2543dd2a, release build)

`loco-orm-bench --only loco-orm,sqlx`, medians in us, loco-orm / raw sqlx:

| Op | SQLite | PostgreSQL |
|---|---|---|
| b1 find by key | 36.6 / 32.1 | 55.6 / 60.7 |
| b2 list 100 | 413.0 / 418.7 | 150.0 / 205.9 |
| b3 insert one | 66.9 / 111.6 | 142.7 / 187.8 |
| b4 update one column | 66.3 / 71.3 | 125.7 / 154.0 |
| b5 eager 100x10 | 4761.7 / 5141.7 | 4522.5 / 4413.5 |

Callgrind, SQLite, `loco-orm-bench --profile loco-orm:OP:2000` minus a 1-iteration run
(setup), whole process incl. the sqlx worker thread:

| Op | Instructions / op | ORM side (bench closure, inclusive) | of which `__fetch` |
|---|---|---|---|
| b3 create | 69.1K | 18.8K | 7.5K |
| b4 update | 75.7K | 19.1K + 11.4K memcpy in the caller | 7.4K |

The rest is SQLite itself (WAL append/checksum, VDBE) on the worker thread.

## Findings

| # | Where | Finding | Src | Before | After | Status |
|---|---|---|---|---|---|---|
| 1 | `write/shapes.rs` (new), `write.rs` `create_statement`, `update_in_with` | P5: per-thread cache of rendered partial INSERT/UPDATE text keyed by (model, write, dialect, column bitmask); first statement of a shape is rendered and compared with the cached path's binds (like `StaticSql::check`), mismatch keeps the shape on the renderer. Renderer drops out of the callgrind top list. | M | callgrind SQLite b3 69.1K, b4 75.7K instr/op; wall SQLite b3 66.9 / b4 66.3 us, PG b3 142.7 / b4 125.7 us | b3 66.2K (-4.2%), b4 71.7K (-5.3%) instr/op; wall SQLite 68.3 / 57.7, PG 153.6 / 137.1 (all ties, <1.3x) | kept (e79f880d). Tests SQLite+PG green except pre-existing env failures (kpi12_apps AR oracle gems missing; trybuild ui drift in expr/scope messages). Conformance: 8864 passed, 0 failed |
| 2 | `write.rs:2738` `update`, `update_flow` | P6 sizing: `update_flow` future 10176 B, `update_in` 9664 B, `update_in_with` 9368 B, `insert_in` 8416 B, `create` 9464 B unboxed (nightly -Zprint-type-sizes). b4's 11.4K memcpy instr/op is consistent with moving the ~10 KB state into its Box. | M (type sizes) | - | - | open, next |
