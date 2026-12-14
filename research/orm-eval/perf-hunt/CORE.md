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
| 2 | `write.rs` `update`, `update_flow`, `update_in_with`, `insert_in_with`, `insert_given`; `exec.rs` `Db::__fetch` | P6: box only the slow arms. Sync `validation_idle` (no hooks/defaults/rules/encryption error) skips the boxed `validation_phase`; `settles` guards a boxed `settle_with`; `before_write_in`, counters, cascades, touches, the pool transaction and the hooked savepoint arm are boxed inside their branch. In `Db::__fetch` the default-isolation transaction (6.9 KB commit future) and the listener `fetch_waited` arm are boxed. `update()`/`update_saved()` no longer box the whole flow. | M | futures: `update_flow` 10176 B (boxed per call), `update_in_with` 9368 B, `create` 9464 B, `Db::__fetch` 7856 B; callgrind b3 66.2K, b4 71.7K instr/op (13.2K of it memcpy); wall SQLite b3 68.3 / b4 57.7, PG 153.6 / 137.1 us | futures: `update_flow` 4864 B (inline, no alloc), `update_in_with` 4272 B, `create` 3624 B, `Db::__fetch` 2920 B; callgrind b3 66.7K (tie), b4 58.4K (-18.5%, memcpy 1.7K/op); wall SQLite b3 74.2 / b4 55.9, PG 149.0 / 127.0 us (ties) | kept (SQLite suite green but for the known kpi12_apps/ui; PG checked with P7) |
| 3 | `driver/mod.rs` `Pool::fetch` | Remaining floor of every write future: `Pool::fetch` is 2592 B, the bulk of `Db::__fetch` (2920 B). | M (type sizes) | - | - | open (size only; no memcpy left on b4) |
| 4 | PG write path (b3/b4), `exec.rs` `Db::__fetch` → `driver::Pool::fetch` | Item 2: PG log (`log_statement=all`, `log_min_duration_statement=0`) over `--pg --profile loco-orm:2/3:N`: each create/update is one Bind + Execute of a cached named statement (`sqlx_s_2`); Parse happens once per connection, no BEGIN/COMMIT, no Describe, no unnamed-statement fallback, no extra statements. Server execute time ~0.02 ms. The rest of the ~130 us is the commit's WAL `fdatasync`: with `synchronous_commit=off` (measurement only, reset afterwards) loco-orm b3 149.0 -> 63.9 us, b4 127.0 -> 56.8 us. Nothing client-side to remove; durability cost belongs to the server config, not the ORM. | M | b3 149.0, b4 127.0 us (sync commit) | b3 63.9, b4 56.8 us with `synchronous_commit=off` | no change (finding only) |
| 5 | `write.rs` `update_in_with` | P7: the whole row (`__binds()`) is cloned only when saved changes are tracked (`track`); otherwise each assigned column and `updated_at` read their one stored bind through the macro's per-column `__bind_at`. | M (callgrind) | b4 58.4K instr/op | b4 57.7K (-1.3%) | kept (SQLite and PG suites green but for the known kpi12_apps/ui; PG grp_aw_correlate dump test flaked once in the parallel run, passes alone) |
| 6 | `write.rs` `labelled`, `create_statement`, `update_in_with` | Every create/update went through `Statement::labelled` → `Label::new`, a global `Mutex<HashMap>` plus a SipHash per write, even on a cached text. Rendered statements are now labelled before `StaticSql::check` / `Shape::check`, so the cached text carries the label, and a hit skips the interning lookup. Also removes a process-wide lock from every write (relevant to item 3). Reads (`render/mod.rs`, `query.rs`) still take it; owner APPS/ast. | M (callgrind) | b3 66.7K, b4 57.7K | b3 65.3K (-2.1%), b4 57.2K (-0.9% on P7; -2.0% on P6) | kept (same runs as row 5) |
| 7 | b3/b4 SQLite floor | raw sqlx on the same ops costs b3 134.0K, b4 88.1K instr/op; loco-orm is at 65.3K / 57.2K. The rest is SQLite (WAL append and checksum, page cache memset, VDBE) on the worker thread: no 10x left on the ORM side of a single SQLite write. | M (callgrind) | - | - | finding only |
