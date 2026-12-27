# Performance and size hunt (started 2026-12-14)

Goal: find 10x wins on every hot path while keeping full Rails conformance, and
remove lines without losing speed or behaviour. Every finding is logged here,
with its status, whether it was **measured** (profile or bench) or **read**
(found by reading code only), and its result once tried. Misses stay in the log.

Measurement rule: compare instruction counts under callgrind as well as wall
time. Between-pass wall-time spread on this box is 15-50%, so a wall-time ratio
within 1.3x counts as a tie.

## Ownership (one owner per file set, to avoid conflicting edits)

| Unit | Branch | Owns |
|---|---|---|
| BENCH | claude/orm-unit-bench | `driver/sqlite.rs`, `loco-orm-sqlite-ffi`, `loco-orm-bench` |
| APPS | claude/orm-unit-apps | `driver/postgres.rs`, `driver/copy.rs`, `pg_value.rs`, `render/`, `query.rs`, `query/`, `load.rs`, `expr.rs` |
| CORE | claude/orm-unit-core | `write.rs`, `write/`, `exec.rs`, `exec/instrument.rs`, `types.rs`, `driver/slots.rs`, `driver/mod.rs` |
| GEN | claude/orm-unit-gen | `loco-orm-macros`, `model.rs` (per-model generated code, compile time) |

Each unit keeps its own log in `research/orm-eval/perf-hunt/<UNIT>.md` and
reports to the coordinator, who folds results into the table below.

## Findings

Status: open / in progress / done / dropped. Source: M = measured, R = read.

### Speed

| # | Area | Finding | Where | Src | Expected | Owner | Status / result |
|---|---|---|---|---|---|---|---|
| P1 | SQLite read | sqlx-sqlite's worker thread sends one channel message per row plus `sqlite3_value_dup` per column; D145 found row buffer 512 = 50, so the consumer waits on the worker. Read on the caller's thread via `SqliteConnection::lock_handle()` and decode from `sqlite3_column_*` directly, reads only. | `driver/sqlite.rs:413-428`, sqlx-sqlite `worker.rs:183-187`, `row.rs:31-50` | R | b2 302 -> 50-80 us, b5 4647 -> 600-900 us (4-7x) | BENCH | BLOCKED as specified (BENCH 7daf07e0): direct 100-row read 54-64 us pinned vs sqlx 184 us (~3x); point read worse (11.7-13.4 vs 7.6-9.7 us). sqlx 0.9.1 lock_handle() deadlocks ~1 in 2000 calls (lost wake-up, worker.rs:365). Own-connection spike (BENCH 3a1c2450, `ReadConn` in loco-orm-sqlite-ffi, no lock_handle): microbench pinned/unpinned 100-row read sqlx 181/516 us vs 44/42 us (4x/12x); point read 7/32 us vs 1.8 us (4x/17x). 8 ffi tests (WAL visibility, checkpoint, fallbacks) pass. Driver wiring, b2/b5, suite, conformance and D proposal pending |
| P2 | SQLite decode | ~25% of b2/b5 instructions are chrono parsing: `parse_from_rfc3339` always fails on SQLite's zone-less text, then `parse_from_str` re-parses the strftime format per cell. Fixed-layout fast parser first, old parsers as fallback. | `driver/sqlite.rs:587-621` | M (callgrind) | ~25% of b2/b5 | BENCH | done caa8f614 (orm-unit-bench): SQLite pinned b2 302 -> 151 us (raw sqlx 153); b5 4647 -> 2952 (raw 1801); b1 6.4, b3 32.0, b4 19.8. Callgrind b5 7.28G -> 5.55G instr (raw 5.62G) |
| P3 | SQLite decode | malloc/free ~15% of b2/b5; part is the per-text-cell `String` in `text()`. | `driver/sqlite.rs` | M | part of 15% | BENCH | partly done caa8f614 (`text_ref` borrows for timestamps); other `text()` callers still allocate |
| P4 | Baseline | Raw sqlx SQLite b2 went 520 -> 163 us between D226 bench-2 and 2026-12-14 while loco moved 440 -> 302. Check that the raw contender's settings did not drift; run raw in loco's exact form; count futex wakeups. PG: loco 131 vs sqlx 320 on b3 disagrees with kpi17/bench-3.json (both ~315). | `loco-orm-bench` | M | n/a (correctness of claims) | BENCH | SQLite done 6a792b80: raw contender did not drift (default/tuned/acquire variants all b2 151-162, b5 1786-1848, pinned, 3 passes); today's raw b2 ~155 is real; D226's 520 came from a different binary (loco-orm-bench raw_sqlx.rs), not rerun. PG b3 discrepancy still open |
| P5 | Write | Compile-time static SQL only fires when every column is written; partial create/update renders every call (6-10 allocations). Cache rendered text per (model, dialect, column bitmask). | `write.rs:1086-1128`, `loco-orm-macros/src/static_sql.rs:105-115` | R | b4 SQLite -2-3% | CORE | done on claude/orm-unit-core e79f880d (log 32016e59): callgrind SQLite b3 69.1K->66.2K instr/op (-4.2%), b4 75.7K->71.7K (-5.3%); wall a tie (SQLite b3 68.3/b4 57.7 us, PG 153.6/137.1). Conformance 8864/0 |
| P6 | Write | `update` future ~18 KB because hook/validation/counter/touch/savepoint arms are laid out even when the model has none; now boxed (one 18 KB alloc + memcpy per update). Split a small fast-path fn for plain models; box only the slow path. `create` has the same shape, unboxed. | `write.rs:2697-2795`, `3074+`, `323` | R | b4 -2-3% | CORE | done on claude/orm-unit-core 06406fbf: slow arms boxed only; update_flow future 10.1 KB (boxed per call) -> 4.9 KB inline, create 9.5->3.6 KB, Db::__fetch 7.9->2.9 KB. b4 71.7K->58.4K instr/op (-18.5%); wall ties. SQLite green; PG pending |
| P7 | Write | Update clones every column via `__binds()` then linear-searches per set column; `same_value` scans `COLUMNS` twice more. Use `__bind_at(i)` with indexes precomputed. | `write.rs:3155-3172`, `3338-3358` | R | ~1% | CORE | in test (CORE): clone only when saved changes tracked, b4 -1.3%. Plus cached write texts carry their Label, skipping a global Mutex+SipHash per write: b3 -2.1%, b4 -2.0%. Read-side Label lock handed to APPS |
| P8 | Write | `change(&self)` clones the record; no owned variant. Add `into_change(self)`. | `model.rs:2334-2339` | R | <1% | GEN | done on claude/orm-unit-gen (SQLite: loco-orm 2704 pass, macros 9 pass, conformance 8865 pass 0 fail; PG pending on merge) |
| P9 | Write | Any `#[model(callbacks)]` wraps every write in BEGIN/COMMIT (2 extra round trips) even when hooks are in-memory only. Open the transaction only for chains with DB-writing or commit-phase hooks. Must keep Rails-visible behaviour (rollback on `throw :abort` semantics). | `gen_model.rs:686-695`, `write.rs:548`, `1931` | R | up to 2-3x latency on hooked models, PG | CORE | assigned to CORE 2026-12-14 as a runtime chain check, cached per type and operation; drop it if PG gains less than 20% |
| P10 | Concurrency | `note_prepared` takes a process-wide Mutex per read and compares SQL against up to 100 strings with long shared prefixes. Hash-keyed LRU. | `exec/instrument.rs:480-505` | R | none single-threaded; contention point at 32+ tasks | CORE | dropped: stubbing note_prepared out entirely saves 139 instr/op (-0.6%) on b1; 8/32/128-task concurrency bench shows nothing beyond the 20-40% run-to-run spread |
| P11 | Concurrency | `std::RwLock` read on `query_logs` per statement. Atomic "configured" flag or ArcSwap. | `exec/instrument.rs:531` | R | contention only | CORE | done (57ab2ff1): AtomicBool checked before the RwLock; b1 23,176 -> 23,170 instr/op (free) |
| P12 | Read | SQL re-rendered every call (1-13 us, 30-130 allocations per D141); b5's 100-bind IN list rendered, rescanned, hashed. A shape cache was tried and dropped (D142.S8); revisit for IN lists and eager loads only. | `query.rs:162`, `load.rs:5568` | R | <1% b2/b5 | APPS | dropped (APPS A2): find 1.4 us/10 allocs, where+order+limit 1.9 us/21, IN(100) 11 us PG; real render ~0.1 us/bind. Render is 1-2 us against a 100s-of-us round trip, so no 10x here |
| P13 | Read | Inlined LIMIT builds a String plus `Arc<str>` per call. | `driver/sqlite.rs:318-358` | R | <0.5 us | BENCH | open |
| P14 | Read | Rows re-collected into a second `Vec<Row>`; each slot sized for the larger PG row. | `driver/sqlite.rs:424-427` | R | <1 us/100 rows; removed by P1 | BENCH | open |
| P15 | Bulk | `insert_all` groups only consecutive rows with the same column list, and each row count gives a new SQL text (poor statement-cache reuse); multi-statement runs clone all rows for retry. | `write.rs:2138-2181`, `499-502` | R | workload-dependent | CORE | open |
| P17 | SQLite b5 | After P2, b5 instructions match raw sqlx but wall is 1.64x: loco makes ~3.3x the futex calls (380k vs 115k per 1000 ops; 0.75 s vs 0.08 s system time). Worker<->caller handoffs via flume; cause of the extra handoffs not found yet. Unpinned, loco b5 is 0.40x raw. | `driver/sqlite.rs`, `driver/slots.rs`? | M (strace) | b5 2952 -> ~1800 or below | BENCH | code read: no extra worker trip (checkout_idle one lock, no ping; one fetch_all). Unpinned 3 passes: b2 loco ~555 vs raw ~1094; b5 loco ~5414 vs raw ~15087 (loco 2-3x faster); pinned raw 1.65x faster on b5 with equal instructions -> wakeup behaviour, not work. Results page must show pinned and unpinned. futex delta did not reproduce (rerun: loco 225k, raw 230-240k per 1000 ops; strace perturbs scheduling): inconclusive, not quoted. b5 gap 1.65x real; P1 spike next |
| P18 | PG read decode | `get_i64`/`get_string`/`get_timestamp` read the binary cell directly, sqlx fallback otherwise. Remaining cost: sqlx DataRow parse, async stream, malloc, per-cell String | `driver/postgres.rs` | M (callgrind) | b2 0.71M -> 0.54M instr/op (-23%), b5 7.96M -> 6.17M (-22%). Tests (APPS 6212ad7e): loco-orm 2710 pass on PG and SQLite; 54 kpi12_apps fails are Ruby-gem env (unverified); 5 new sqlx-parity tests pass (int widths, timestamps, infinity, text, LATIN1 fallback). Conformance PG 8865 pass 0 fail. Pushed claude/orm-unit-apps 72756d6a; merge pending | APPS | done on orm-unit-apps; full test output re-check requested |
| P16 | Driver | Diesel's in-thread SQLite does find-by-key in 2-3.6 us vs ~41 us for loco and sqlx in kpi17/bench-3.json. Same root cause as P1. | `research/orm-eval/state/kpi17/bench-3.json` | M | see P1 | BENCH | covered by P1 |

### Size (full Rails conformance kept; owner decision 2026-12-14)

Measured: `loco-orm/src` 127,365 lines = ~96,300 code, 15,460 doc comments,
1,480 comments, 8,360 blank, ~5,800 unit tests. 5,004 functions, 623 private
functions with one call site. `#[model]` expands to ~3,470 lines and ~330
functions per model (D3790); fixed per-model items dominate.

| # | Area | How | Lines | Risk | Owner | Status |
|---|---|---|---|---|---|---|
| S1 | Python wheels committed in `loco-orm/src/` (1.5 MB) | delete | n/a | none | coordinator | done d68232ce5 |
| S2 | Tiny one-call helpers from the cyclomatic-complexity splits (0daf1841e, 4e109eed8, 11044d79c, e0493e3d0, e9550378b added ~3.4k net) | inline where it reads better | 2-3k | low | each owner, in own files | CORE 5271b5cb: types.rs and write/assoc.rs -30 lines (3-D arrays reuse 2-D; Built::get delegates); b1/b3/b4 ties. APPS: nothing worth folding |
| S3 | Executor delegation copied for `Db` / `Connection` / `Transaction` | default methods over a shared accessor | 0.2-0.3k | low | CORE | open |
| S4 | `Bind` vs public `Value`, same 17 variants | make one a view of the other | ~0.15k | low | CORE | dropped: a narrower in-file version also fails (Value is public; to_value mapping still needed) |
| S5 | sea-query quirk emulation and dead S2 scaffolding in the renderer (`#![allow(dead_code)]`, "byte-identical to legacy sea-query") | drop dead paths; keep anything a conformance row needs | 0.3-0.8k | medium | APPS | done 6aad27bb: four file-level `allow(dead_code)` removed; dead ARRAYS const dropped; BindsOnly and 5 SinkExt helpers moved to cfg(test). Net 0 lines; the lint now guards against new dead code |
| S6 | Six overlapping schema readers (`migrate/reflect.rs`, `render/reflect.rs`, `migrate/catalog.rs`, `schema_cache.rs`, `dump.rs`, `structure.rs`, `drift.rs`, 8.2k) | one reflected-schema model | 1-1.5k | medium | APPS | done (APPS 78079563, A8), NO line saving: 8238 -> 8247 (+9). drift.rs now reads `schema().columns_if_exists` (one reader fewer, but a ~55-line DbColumn->type-word adapter eats the saving); PG charset/collation delegate to SchemaReader. Not folded: dump.rs type parser (finer variants the Rails dump DSL needs; byte-identical dump risk), schema_cache on-disk format, catalog.rs (in-memory ops). Estimate of 1-1.5k was wrong. Suites green (2711/2711 SQLite+PG excl. kpi12_apps env; conformance PG 8865/0) |
| S7 | `load.rs` type-level preload: 7 near-identical `Inverse<R>` impls, 38 Mark/Adopt/Count impls | generic flag or `macro_rules!` | 1-1.5k | high (compile errors are API) | APPS | dropped (APPS A7): the only true copies are Declared/DeclaredStrict (~25 lines) and NoInverse/InfoInverseOf (~12); merging needs a marker type and `#[model]` names DeclaredStrict. Mark/Adopt bodies all differ |
| S8 | Two dirty-tracking systems, three "new record" shapes | merge | ~0.4k | medium | CORE | dropped: the dirty-tracking comparisons differ, and the 3 public shapes hold different data. Only the shared lookup was merged (S2) |
| S9 | Per-model generated code (~330 fns) | move fixed per-model items into blanket generic impls; cuts user compile time | large in expansion, not in src | medium | GEN | ceiling measured: dropping all XChanges forwarders (~380 of ~3470 lines/model) = -6 to -12% build time (release 11.0->9.8 s, dev 13.2->11.6 s, incr 14.5->13.7 s, 30-model crate). Build time ~linear in expanded lines; 10x needs NewX/LoadedX/per-column redesign. In progress |
| S10 | Doc comments narrating Rails provenance / decision IDs (3,219 mention Rails, 895 cite D-IDs) | keep API docs, drop provenance | 5-7k | none | last, one pass, after code changes merge | open |
| S13 | Per-model expansion baseline (GEN): 1-col model 1,436 lines / 138 fns; 10-col 2,947 / 266. Biggest fixed blocks: `XChanges<T>` forwarding ~380 lines, `NewX<State>` ~260, `LoadedX` ~220. 30-model crate: release clean 11.0 s, dev clean 13.2 s, dev incremental after one column 14.5 s (no incremental benefit). Front end dominates: type_check 4.2 s, borrowck 3.5 s, coherence 3.15 s, expand 1.4 s | move forwarding into generic loco-orm code | large in expansion | medium | GEN | measured; prototype in progress (cargo install of measureme `summarize` denied by classifier, not retried) Cause of no incremental benefit (GEN G2): span shifts. A line-adding edit moves every later `#[model]` call site, so all later expansions rehash; same-length edit 5.1-5.6 s vs 14.5 s; nightly `-Zincremental-ignore-spans` gives 5-6 s. One model per file (the generated layout): add-column 12.3 s, comment line 5.6-5.9 s, same-length edit 5.3 s. So only adding a column costs the extra ~7 s; cause FOUND, not fixed (GEN G5): rustc redoes all of type_check and borrowck when the crate gains ANY new impl block (inherent or trait, local or std). Appending `struct D;` costs 4.5 s; with one impl of any kind, 10.3-10.6 s; at 10 models the extra cost is ~2 s. Each column adds ~25 impl blocks, so removing the 8 derive/marker impls (Col<N>, named markers) gains nothing. Only a column with zero impl blocks would win, which means redesigning the generated surface. Spike (GEN, branch claude/orm-unit-gen-s13spike, not merged; plain columns emitted from generic code): release clean 11.0 -> 7.6 s, dev clean 13.2 -> 8.9 s (-31..33%), add-column 12.3-14.5 -> 9.2 s. MISSES the <=6 s bar: add-column now sits at the comment-edit floor (~9 s = per-model fixed impls + span shift). Errors keep column names but gain full module paths and the `Col<_, _, I>` index; arithmetic diagnostic wording changes. Not proceeding; clean-build -31% kept as a finding for a later generated-surface redesign. |
| S11 | Hand-rolled Rails ConnectionPool (`driver/slots.rs`, reaper, `connection_pool.rs`, `opentx.rs`) | kept: Rails conformance needs its behaviour | — | — | — | not pursued |
| S12 | Arel string builders and Graphviz renderer used only by conformance | kept: Rails conformance | — | — | — | not pursued |

## Write floor (CORE, 2026-12-14)

- PG: each create/update is one Bind+Execute of a cached named statement; server executes in ~0.02 ms. With `synchronous_commit=off`, b3 149 -> 64 us, b4 127 -> 57 us: ~75 us per write is the server's WAL fdatasync. Nothing client-side to cut.
- SQLite: raw sqlx b3/b4 134K/88K instr/op; loco-orm 65K/57K. The rest is the SQLite engine, so a single write has no 10x left on the ORM side.

## Concurrency (CORE, 2026-12-14)

- 8/32/128 tasks, both DBs: loco-orm matches or beats raw sqlx on b1-b4. Below raw sqlx: SQLite b2 (0.76-0.99x) and PG bulk_insert_1000 (0.91x, P15 next). On 4 cores the database is the bottleneck, not our locks.
- `SlotPool::gauge()` (CORE 83010661): lock-free pool counts for the P1 gate. b1 +0.4% Ir (within run spread), b2 a tie; kept.
- `driver/slots.rs`: clock read with no Mutex; `settle()` reads the clock before the pool lock. Kept; gain within noise.
- Gap found: `exec/cache.rs` `Cached`/`Skipping` don't forward `__target_verified`/`__verified`, so an upsert inside `cached` re-checks the unique index each call. Assigned to CORE.

## Eager loading (APPS A3, 2026-12-14)

- `load.rs` key sets moved from SipHash to FxHashSet: has_many-through on PG 2.99G -> 2.24G instructions (-25%); wall -5..-15% (within spread). Rest is row decode and allocation. Tests: SQLite 2710 pass, PG 2708 pass (d1838_joinable_callbacks 2 failed in the full run, 4/4 alone: flake suspected, unconfirmed); 54 kpi12_apps env failures.
- SQLite eager loads ~3x slower than PG (nested 17 ms vs 4.5 ms): `driver/sqlite.rs` per-row path, handed to BENCH with P1.

## SQLite direct reads (BENCH P1, 2026-12-14)

- Design: an own read-only `sqlite3*` (loco-orm-sqlite-ffi `direct.rs`), with no sqlx lock_handle and no worker-thread hop. Used only for reads outside a transaction on file DBs in WAL mode; up to min(max_connections, 8) connections, opened lazily. Falls back to sqlx on any error, and when the pool is closed, saturated or cold. A non-read statement naming temp/attach/detach turns it off for the process.
- Results, us/op (A/B, 3 passes):

| Op | Pinned sqlx | Pinned direct | Unpinned sqlx | Unpinned direct |
|---|---|---|---|---|
| b2 list 100 | 186-196 | 71-75 (2.6x) | 562-584 | 71-74 (8x) |
| b5 eager load | 3780-3960 | 910-995 (4x) | 6240-6590 | 940-950 (6.7x) |

- b5 callgrind: 18.4M -> 9.6M instructions per op. b1, b3 and b4 are unchanged.
- Conformance 8865/0 and loco-orm SQLite 2708 on the spike.
- Before landing: off when configure_connection is set, driver parity tests, full suites. Needs a D row reversing D145 for reads.
- Known costs: about 0.44 us/row of synchronous step on the runtime thread; pool_status doesn't count direct reads.

## Read-side labels (APPS, 2026-12-14)

- `render::select` reads its Label from a per-thread cache keyed by the model name's address. There is no mutex and no hash, and a miss falls back to the interned `Label::with_retry`.
- Micro-bench: 1 thread 40.6 -> 3.3 ns/call; 4 threads 1048 -> 6.2 ns/call (169x, since the old path serialised on the mutex).
- End to end on PG (A4b, 3 interleaved runs): b1 find gains +10..+18% at 8 tasks and +13..+21% at 32. b2 and b5 are ties within spread. The 169x applies to the label call alone, not to a read.
- 174d52df. SQLite 2711 and PG 2710 pass, plus the 54 kpi12_apps env failures. One PG hstore failure was a leftover scratch database.

## End to end: app C2 vs Rails (APPS A5, 2026-12-14)

- Same SQLite seed: 50 users, 1000 posts, 5 comments and 3 tags per post. Loco release build vs Rails 8.1.4.1 on one puma process with 10 threads. 4 cores shared with the client; one 8 s run per cell. Raw output is in `perf-hunt/e2e/`.

| Request | Conc | Loco req/s, p50 | Rails req/s, p50 | Ratio |
|---|---|---|---|---|
| index (20 posts, author and tags) | 1 | 611, 1.49 ms | 153, 6.20 ms | 4.0x |
| show (author, tags, comments with authors) | 1 | 824, 1.18 ms | 313, 2.81 ms | 2.6x |
| create (2 tags) | 1 | 562, 1.69 ms | 232, 4.11 ms | 2.4x |
| index | 8 | 1663, 4.7 ms | 127, 55 ms | 13x |
| show | 8 | 2627, 3.0 ms | 169, 45.7 ms | 15.5x |
| create | 8 | 672 (p99 181 ms) | 120 | 5.6x |

- Fair baseline (A5b): Rails on clustered puma (4 workers x 5 threads), oha client, conc 8, 3 runs x 8 s. req/s:
  - index: Loco 1526-1684 vs Rails 522-563 (~3.0x); p50 4.6-5.1 vs 13.2-14.2 ms.
  - show: 2422-2716 vs 750-896 (~3.2x).
  - create: 722-859 vs 280-359 (~2.6x). 422s were a bench artifact (A5c): the client reused random titles, so slugs collided. The rate matches chance, and a unique-title client got 1200/1200 201s. Success-only: Loco 691-815 vs Rails 274-351 (~2.6x).
- The single-process 13-15x above came from a weak Rails baseline. Publish ~3x. The Loco binary predates the label change and P1.
- Loco profile: SQLite `sqlite3_step` is up to 61% of instructions, and axum, the handlers and the ORM together 31%. Both sides run the same 5 statements, and no ORM frame stands out.

## Test-quality finding (verify 151 mutants, 2026-12-14)

- The first valid mutants run (isolated target dirs, D3801) covered shard 0/12 = 197 mutants of `render/` and `write.rs`. I stopped it after 50, about 5 h short of the end.
- Of those 50: 35 unviable, 3 caught, 12 missed (20% of viable).
- The selection runs `--lib` only, and the lib tests barely exercise these files; the integration and conformance suites do. Examples missed: `write.rs:417 == -> !=` in equalities, `render/mod.rs:133 * -> +` in dollar_number, `write.rs:549 pool_of -> None`.
- Next: pick a fast integration subset per file for mutants.sh (protected; needs a D), then rerun as a separate long job, not inside verify.

## Correctness risk found by the hunt

- `driver/sqlite.rs` calls `set_strict_strings` through one sqlx `lock_handle()` per new connection; lock_handle can deadlock (~1 in 2000 in a bare loop). Possible hang about 1 in 2000 new SQLite connections. Not reproduced inside loco. Assigned to CORE. Fix approved 2026-12-14: a `sqlite3_auto_extension` hook in loco-orm-sqlite-ffi sets DQS off inside `sqlite3_open_v2` for threads named `loco-sqlite-strict-*`. No lock_handle and no extra round trip; tested with 5000 connections under a timeout.
- Fixed by CORE in 4103e8ee (`loco-orm-sqlite-ffi/src/strict.rs`; driver/sqlite.rs no longer calls lock_handle). Tests: 5000 opens under a timeout; 200 pools x 4 connections. Pending push.
- S3 (CORE): `__target_verified`/`__verified` default to `__hooks()`. That removed 6 pool overrides plus the forwards in Routed, the guard macro and PreventWrites, and fixed `Cached`/`Skipping` re-running the D220 index check on every upsert.
- P15 (CORE): bulk insert -16% instructions per batch, wall time a tie; the single-create path shares the code.

## PG read-path profile (APPS A9, cb0f003b)

Per op: b2 0.538M Ir, b5 6.16M Ir (unchanged since A1). Top self cost in loco-orm: `binary_cell` 16% of both; then `get_timestamp`, `__found`, `get_string`/`get_i64`, `decode_required`. In b5, malloc/free is ~19%.
Candidates: (1) resolve format/oid once per result set in `binary_cell`; (2) direct day/micro arithmetic in `get_timestamp`; (3) move rows instead of cloning in `Include::load_with`; (4) `warn_unknown_oids` once per result set; (5) cache the per-model SELECT column-list text; (6) reserve capacity in `fetch_models`; (7) remove the middle layer of the 3-call decode chain (`__found` -> `decode_required` -> `SqlType::decode`; GEN+CORE, parked).
Status: 1, 2, 4 go (keep if >=2% Ir on b2 or b5), then 5 and 6; 3 needs a read-through first.
Outcome (APPS A10): none of 1, 2, 4, 5, 6 reaches 2%. (1) Measured worse: +0.8% b2, +1.2% b5; reverted. (2) Best case ~1%. (4) Already once per result set; 0.57% b2. (5) 0.8%. (6) 0.7%. Nothing kept. The read-path cost is in sqlx (per-cell `try_get_raw`, `DataRow` parse) and malloc, not in loco-orm. Next: read `load.rs` for item 3 (43.1M, 3.3% of b5; most of it is inlined std growth and clones). Then a design note (A11) on decoding `DataRow` bytes directly while keeping sqlx as the only driver.
Item 3 dropped (APPS A11): `load_with` cost is spread thin (~215 Ir per child; `load.rs` lines 0.9% of b5); best case ~1%. Design note on direct DataRow decoding renumbered A12.
Direct DataRow decoding (APPS A12, prototype `perf-hunt/rowproto`): 257 -> 222 Ir per cell (-13.8%); the `try_get_raw` floor is 90 Ir, and no public sqlx 0.9 API goes below it. Ceiling: ~5% of b2/b5 Ir. sqlx (`DataRow` parse, recv, `try_get_raw`) plus malloc is ~70% of the PG read path. Declined: ~90 added lines that cross into CORE's `Row`, and invisible in wall time. Next: an allocation-site count for b2/b5 (malloc/free is ~22% of b5).
Allocations (APPS A13, dhat): b2 335 blocks/op (~3.35 per row), b5 3543 (~3.2 per row). 93% are the 2 owned `String` fields per row plus sqlx's `DataRow` body. Avoidable in loco-orm: ~20 blocks (6% of b2, <1% of b5). Dropped. PG read path CLOSED: loco-orm sits at the sqlx floor; no 10x is available on PG reads without leaving sqlx.
Next (APPS): line-reduction pass on its own files (unreached code, near-duplicates; keep a change only if it removes >= 30 lines).

## Merge 2026-12-15 (after verify 151)
Merged into zen-cerf: CORE 8501f395 (P15, S2, S3, gauge, strict-strings hang fix), APPS 8ad96593 (S6, A4-A13), BENCH eb4ab042 (ffi `ReadConn`, P1 notes), GEN 6e5b9c80 (notes). One conflict (ffi dev-dep tokio features; kept the superset).
BENCH P1 (direct SQLite reads: b2 2.4x pinned / 7.5x unpinned, b5 4x / 6.5x) NOT applied. It reverses D145, an owner decision ("one driver, sqlx ... No second SQLite driver; SQLite speed is not a product goal"). Patches apply cleanly; held for the owner.
P9 (CORE ae41250c), kept: a hooked save whose callbacks are all the defaults skips BEGIN/COMMIT after one probed transactional save (cached per TypeId and op, per thread). PG wall: create 254 -> 133 us (-48%), update 264 -> 124 us (-53%). SQLite: create -48%, update -51%. Ir per op: PG -62/-61%, SQLite -45/-48%. Never skips with counter cache, touch, dependents, lock_version, query rules, a pinned connection, an open outer tx, or runtime-registered callbacks; an early stop caches nothing. All 31 BEGIN-placement tests unchanged. To merge after the current merged-tree test run.
Merged tree 0308f52aa (with P9): loco-orm + ffi 2,782 passed, 0 failed (SQLite + PG, kpi12_apps included); clippy -D warnings clean. The 3 earlier be_fault_telemetry PG failures were a full disk (36 GB target/debug); cleared.
b3/b4 after P9 (BENCH 1e56e47e6, zen-cerf 7a0e04f3a), in µs/op, b3/b4:

| Variant | SQLite pinned | SQLite unpinned | PG pinned | PG unpinned |
|---|---|---|---|---|
| loco plain | 48/24 | 95/69 | 191/155 | 319/263 |
| loco hooked (P9 skip) | 48/28 | 98/75 | 184/192 | 256/230 |
| loco hooked+tx | 67/42 | 165/144 | 392/320 | 446/418 |
| raw sqlx | 52/32 | 144/107 | 706/535 | 641/519 |
| SeaORM 2.0.4 | 302/97 | 486/205 | 844/721 | 691/674 |

With P9, a hooked model costs the same as a plain one. PG raw sqlx being 2-3x slower than loco is unexplained; it must be resolved before any public claim. PG spread is up to ±25%.
Rails conformance on merged tree 0308f52aa+ (P9 in): 8,865 passed, 0 failed.
PG raw-sqlx gap explained (BENCH efcdf2093). (1) sqlx's default `test_before_acquire=true` pings on every acquire; loco defaults to off. With the ping off, raw pinned b3 drops 620 -> 561. (2) A sqlx `Pool` acquire/release on every statement costs 2-3x on PG. On a held raw connection: b1 68-72, b3 176-297, b4 150-201 µs; loco b1 63, b3 174, b4 166. So loco matches the raw floor, and its lead over pooled raw sqlx is pool overhead, not less work. The page shows two raw rows: pooled with the ping off, and held connection (floor).
Full b1-b5 matrix after P9 (BENCH 4157ccde1, zen-cerf 7a0e04f3a, P1 not applied). Median µs/op, as loco / raw sqlx / SeaORM:

| Setup | b1 | b2 | b3 | b4 | b5 |
|---|---|---|---|---|---|
| SQLite pinned | 8 / 18 / 32 | 177 / 214 / 313 | 48 / 52 / 302 | 24 / 32 / 97 | 4011 / 2451 / 4755 |
| PG pinned (raw: ping off) | 65 / 135 / 278 | 180 / 328 / 540 | 191 / 561 / 844 | 155 / 501 / 721 | 2066 / 2291 / 3063 |
| PG unpinned (raw: ping off) | 83 / 119 / 238 | 262 / 331 / 438 | 319 / 420 / 691 | 263 / 355 / 674 | 2136 / 2302 / 3290 |

SQLite unpinned (raw not tuned, do not publish the raw b2/b5): loco 42 / 686 / 95 / 69 / 7025.
The only row where loco loses: SQLite pinned b5, 1.6x slower than raw (the sqlx worker-thread cost; P1 cuts it to ~980).

## Broader ops c1-c11 (BENCH 07e7d647c, zen-cerf 7a0e04f3a). µs/op, pinned SQLite, loco / Rails 8.1 (no YJIT) / raw sqlx / SeaORM 2.0.4

| Op | loco | Rails | raw sqlx | SeaORM |
|---|---|---|---|---|
| c1 nested includes | 2225 | 13880 | 1779 | 2930 |
| c2 through includes | 867 | 7657 | 807 | 807 |
| c3 polymorphic includes | 383 | 2996 | 428 | 411 |
| c4 scope join | 200 | 678 | 217 | 235 |
| c5 insert 1k rows (per batch) | 2713 | 44430 | 2001 | 3896 |
| c6 update_all | 11.7 | 111 | 22.6 | 33.8 |
| c7 delete 100 rows (per batch) | 202 | 434 | 132 | 457 |
| c8 count | 47 | 134 | 47 | 58 |
| c9 exists | 8.9 | 117 | 18.9 | 32 |
| c10 pluck 100 | 78 | 174 | 80 | 99 |
| c11 find_by indexed | 7.6 | 59 | 19 | 32 |

PG pinned, Rails/loco: c1 9.2x, c2 10.7x, c3 10.2x, c4 5.0x, c5 6.1x, c6 5.7x, c9 6.5x; c8 a tie (~925 µs on all four).
Misses: unpinned SQLite c10 (loco 265, Rails 171: cross-core hop); unpinned PG c7 (loco 5140, raw 2759, Rails 3484; cause unknown, assigned); raw sqlx beats loco on pinned SQLite c1/c5/c7.
c7 PG: noise, not loco. Both stacks send identical SQL (550 DELETEs, no tx, no SELECT). Postgres timing is bimodal (~2.0-2.7 ms or ~4.2-5.7 ms per 100 rows) in both stacks, pinned or not. Dropped from the loco-vs-raw claims. Pinned SQLite c1/c5/c7: statement, transaction and syscall counts match raw, so the gap is per-row CPU in the ORM layer. Next: callgrind of c1 and c5, loco vs raw.

## A14: callgrind on SQLite c1/c5, loco vs raw (BENCH, 15 Dec)

Instructions executed per op (Ir/op), loco / raw:

- **c1** (3-level nested include): loco 10.57M, raw 12.55M, so loco is 0.84x. Loco executes fewer instructions, so the c1 wall-clock gap is not instruction count. Most of the cost is malloc/free (~3.0M) and sqlite3VdbeExec (0.89M).
- **c5** (insert 1000 rows, per batch): loco 32.15M, raw 21.58M, so loco is 1.49x.
  - chrono strftime in the SQLite timestamp bind: 4.3M (13%).
  - stored_row_into: 1.02M.
  - render insert_owned + push_bind + bind_owned: 0.82M.
  - malloc/free: ~3.8M.

Routed fixes:
- BENCH: hand-written timestamp formatter; parse_naive_fast.
- CORE: stored_row_into, InsertMany::statements, Bind drop, truncate_micros.
- APPS: render binds, Include load_with.

Line-reduction passes wait until these land.

## A15: SQLite timestamp formatter (BENCH, 15 Dec, merged)

- Change: `format_naive` replaces chrono's strftime in the SQLite timestamp binds. It falls back to chrono outside years 0..=9999 and for leap-second nanos.
- Test: a byte-for-byte test against chrono (`format_naive_matches_chrono`).
- c5: 32.15M → 26.40M Ir per batch (−17.9%). Gap to raw sqlx is now 1.22x (was 1.49x).
- c1: 10.57M → 10.34M Ir/op (−2.2%, noise-level).

## S14: APPS join-literal collapse (15 Dec, merged)

- Change: 15 hand-written `JoinAst` literals now go through `plain_join`.
- Lines: −101 net. Generated SQL is unchanged.
- Dead-code scan, dropped: every never-executed function of 30+ lines has a caller or is public API.
- Follow-up: `Include::map_loads` replaces five rebuild literals, −47 lines. APPS total: −148 source lines.

## Q1: mutation score, shard 0/50 (15 Dec)

- Script: D3803 mutants.sh, ORM_PG_URL set, run on the tree from before the A15/S14 merges.
- Result: 18/36 caught (50%), 12 unviable.
- All 18 misses are in `render/mod.rs` and its `inline_binds`, `distinct_column`, `strip_direction` and `dollar_number` functions, which the selected test binaries do not pin. Routed to APPS for targeted unit tests.
- The shard 0/100 trial scored 12/13, so the score depends on which shard runs.

## E1: end-to-end app on SQLite after P1 and all merges (APPS A20, 15 Dec)

- Setup: oha, 8 connections, release build, fresh seeded DB, 3 runs.
- Results (req/s; vs Rails clustered):

| Endpoint | req/s | Before (A5b) | vs Rails clustered |
|---|---|---|---|
| index | 7051–7647 | 1526–1684 | ~13x |
| show | 7379–8066 | 2422–2716 | ~9x |
| create | 944–1006 | 722–859 | ~3x |

- Latency: p50 index ~1.1 ms (was ~4.8 ms). Create p99 is ~105 ms, which is SQLite's writer lock.
- The gain is the sum of every change since A5b, not P1 alone.
- Raw numbers: perf-hunt/e2e/fair_oha_c8_p1.txt.

## E2: three-way app proof (APPS A21, 15 Dec)

Setup:
- oha, 8 connections, release builds, fresh seeded DB, 3 × 8 s per cell, median.
- The client shares the 4 cores with the server.
- Rails is puma -w4 -t5 (clustered).

Results: req/s (p50 / p99 ms).

| Endpoint | Rails | Old Loco + SeaORM | New Loco | New vs Rails | New vs SeaORM |
|---|---|---|---|---|---|
| SQLite index | 653 (11.4/30.3) | 784 (10.1/16.6) | 6657 (1.16/2.57) | 10.2x | 8.5x |
| SQLite show | 1165 (4.3/24.2), noise | 2460 (3.2/5.3) | 7055 (1.12/2.0) | 6.1x | 2.9x |
| SQLite create | 454 (13.7/79.8) | miss: 85% HTTP 500 "database is locked"; real 201s are 618–655 | 958 (2.5/105) | 2.1x | ~1.5x (vs real 201s) |
| PG16 index | not run (pg gem not installable) | 1676 | 1847, noise (22% spread) | n/a | 1.1x |
| PG16 show | not run | 2219 | 3408 | n/a | 1.5x |
| PG16 create | not run | 1466 | 2187, noise | n/a | 1.5x |

These figures replace E1's "vs Rails" ratios, which came from an older Rails baseline. Raw files:
perf-hunt/e2e/three_way/.

## Q2: mutation score after the A19 tests (15 Dec)

- Shard 0/50 on 2b6a53122: 37/37 caught (100%), 12 unviable. It was 50%.
- This is one shard of 50. A full-population score needs more shards; the next verify run covers it.

## M2: full matrix on 2b6a53122, after P1 (BENCH, 15 Dec)

Method: µs/op, the median of 3 passes of 5 runs each, one process at a time, Rails without YJIT. Data: perf-hunt/BENCH.md,
m2-data/ and m2-run.sh.

**SQLite pinned, loco / raw / SeaORM:**

| Op | loco | raw | SeaORM |
|---|---|---|---|
| b1 | 7 | 15 | 27 |
| b2 | 58 | 162 | 326 |
| b3 | 39 | 47 | 218 |
| b4 | 28 | 27 | 82 |
| b5 | 768 | 2220 | 4289 |

- b5 went 4011 → 768 (P1) and is now 2.9x faster than raw.

**PG pinned, loco / raw (ping off) / SeaORM:**

| Op | loco | raw | SeaORM |
|---|---|---|---|
| b1 | 51 | 94 | 213 |
| b2 | 157 | 283 | 448 |
| b3 | 178 | 244 | 406 |
| b4 | 171 | 187 | 376 |
| b5 | 1847 | 1743 | 2906 |

**c-ops, SQLite pinned, loco / Rails / raw:**

| Op | loco | Rails | raw | Rails ÷ loco |
|---|---|---|---|---|
| c1 | 703 | 11547 | 1964 | 16x |
| c2 | 267 | 6615 | 468 | 25x |
| c3 | 127 | 2513 | 319 | 20x |
| c4 | 104 | 555 | 144 | 5x |
| c5 | 1906 | 38018 | 1774 | 20x |
| c6 | 10 | 116 | 18 | 12x |
| c7 | 141 | 406 | 90 | 3x |
| c8 | 23 | 99 | 34 | 4x |
| c9 | 3 | 99 | 14 | 33x |
| c10 | 25 | 138 | 56 | 6x |
| c11 | 6 | 46 | 16 | 8x |

**Where raw sqlx still wins:**
- SQLite pinned: c5 (1906 vs 1774) and c7 (141 vs 90).
- PG: c5 pinned (10937 vs 8064). c1 PG is a tie.
- SQLite unpinned: loco is fastest everywhere except c5.

**Callgrind:**
- c1: 5.83M Ir (0.46x raw).
- c5: 25.69M Ir per batch (1.19x raw).

PG c7 is bimodal on every stack and is not ORM cost.

## M2a: SQLite c7 (delete_all of 100 rows) is a tie (BENCH and CORE, 15 Dec)

- Raw sqlx in M2 ran without loco's tuned pragmas.
- Interleaved rerun, pinned, median µs: loco 115, raw default 117, raw tuned 130. All three show the same bimodal checkpoint noise.
- CORE, with matched pragmas: loco 56–58 µs vs raw 57–59 µs.
- Results page: report c7 SQLite as a tie, noise-dominated.
- Shard 1/50: 19/24 caught (79%), 25 unviable. Over shards 0–1: 56/61 (92%).
- The 5 misses are all in write.rs: scope_condition :204, lock_expected :165, saved_of_insert :315/:317, and stamp_of
  :128 (NaiveDateTime arm). Routed to CORE.

## V1 — merged head 8899fe4c7 verified (15 Dec)

- loco-orm + ffi: 2,801 passed / 1 failed; conformance 8,865 / 0.
- The one failure, `be_fault_telemetry::pg_upsert_many_cancelled_while_blocked_is_typed_and_applies_nothing`, hit a server `StatementTimeout` in its setup (line 76) while the container was under load after a restart. The file passed 3/3 when rerun alone. Logged as a load-sensitive test, not a regression.

## M3 — full matrix on b59ec6886, raw SQLite tuned (BENCH, 15 Dec)

Tables: perf-hunt/BENCH.md; data: perf-hunt/m3-data/. 3 passes × 5 runs, µs/op. Rails without YJIT.

- SQLite pinned, b1–b5 loco/raw tuned/SeaORM: 6.5/17.6/25.7 · 57.6/157/231 · 30.4/51.3/208 · 18.7/22.5/82.5 · 746/1835/3875.
- PG pinned, b1–b5 loco/raw ping off/SeaORM: 56/78/151 · 147/222/307 · 130/184/282 · 121/160/261 · 1273/1383/2086.
- SQLite pinned c-ops vs Rails: c1 494 vs 9896 (20x), c2 256 vs 5621 (22x), c5 1616 vs 32140 (20x), c9 2.0 vs 83 (41x), c11 3.8 vs 43.6 (11x).
- Ties with raw (within noise): SQLite c5 (1616 vs 1609) and c7; PG c1, c5, c7. PG c8 count: loco 498 vs raw 436 (1.14x, under the 1.2x noise bar; watch).
- Caveat: the VM restarted before the run, so PG absolutes are lower than M2. Compare within M3 only. Raw SQLite unpinned c-ops collapse (32-connection pool on 4 vCPUs suspected, not isolated).

## M4 — unpinned raw SQLite collapse and PG c8 (BENCH, 15 Dec)

- Pool sizes were already matched at 32 for all three stacks. The raw collapse does not change with pool size (1–32). It scales with core count: raw c1 is about 1.4 ms on one core and 9–11 ms on 2–4 cores, while loco stays about 0.5 ms. Raw does 123k voluntary context switches per c1 run vs loco's 3.6k. This points to sqlx-sqlite's per-connection worker thread, which costs a futex wakeup per statement, while loco's FFI reads run on the caller's thread. Not isolated by patching sqlx. Page wording: pinned = like-for-like; unpinned raw reflects sqlx's threading model.
- PG c8 isolated, pinned: loco 112 µs vs raw 151 µs (ping off). M3's 498 vs 436 was a sequence effect inside the full c1–c11 run.
- Correction (BENCH): M2/M3 raw PG c-ops already ran with the ping off; the ping-on figure (178) came from BENCH's own M4 script. No rerun needed. A held-connection floor exists only for b1/b3/b4; one for c-ops is being added.

## M5 — PG held-connection floor for all ops (BENCH, 15 Dec)

PG pinned, µs/op, loco / raw pooled ping-off / raw held (floor): c1 1092/1085/874, c2 632/819/566, c3 450/577/408, c4 225/347/224, c5 9586/9881/9082, c6 131/189/129, c7 1303/1478/1297, c9 54.1/77.5/54.0, c10 119/134/102, c11 62/81/57. c8 in the full sequence is noise; use M4's isolated 112 vs 151.
Raw held b-ops pinned: b1 53.5, b2 178, b3 129, b4 118, b5 1340.
Loco sits at the held floor on c4/c6/c7/c9 and between the floor and pooled raw on the rest. c1 is the largest gap to the floor (1.25x).

## Q3 — mutants shard 1/50 rerun on 9edf2187c (15 Dec)

21/24 caught (87.5%), 25 unviable. CORE's tests killed the earlier 5. Three survivors remain, all in write.rs and routed to CORE: kept_decimals → vec![] (:259:5), `!=` → `==` in kept_decimals (:259:16), and the deleted bigint arm in bumped (:138:9). Shards 0–1 combined: 58/61 (95%).

## M6 — PG c1 gap to the held floor (BENCH, 15 Dec)

loco 1092 vs held raw 874. Same 3 statements per op, same round trips, and loco uses 16% fewer client instructions (3.97M vs 4.72M). The gap is client idle time between statements (mean 95 µs vs 50 µs), together with allocator churn (649 brk calls vs 14). Malloc tuning recovers only 5–10%. Interleaved medians: loco 1200 ≈ pooled raw 1216 vs held 892, which points to pool acquire/release per statement. Next: test loco c1 on one held connection and count acquires per op.
- M6b: pool acquire is ruled out. Loco c1 on one held connection, or inside a transaction, is no faster. Next: a prototype to cut decode-path allocation.
- M6c (dead end): loco makes only 5% more allocations per c1 than held raw (2,236 vs 2,129), and most are inherent: one String per text cell, plus sqlx's own decode. The difference is glibc trimming the main arena after loco's frees (649 brk calls) and faulting the pages back on the next statement. That is a process-level allocator setting, out of reach under forbid(unsafe_code). The results page shows loco c1 as measured (equal to pooled raw, 1.25x the held floor) with no tuned-allocator row, because loco is not given settings raw doesn't get. PG c1 hunt closed.

## M7 — SQLite c5/c7 profile (BENCH, 15 Dec)

Only three ops are above 0.8x of raw tuned on SQLite pinned: c5 at 1.00, c7 at 0.98 and b4 at 0.83. The c5 instruction count is loco 253.6M vs raw 228.9M (+10.8%). About 70% is the SQLite engine itself, the same for both stacks. Loco's extra cost is stored_row_into (7.5M) and timestamp formatting (format_naive plus from_utf8_lossy, 8.7M, against raw's 10.1M for chrono). c7's time is mostly the c5 insert path in its setup. Verdict: c5 and c7 are SQLite-bound ties. A small format_naive trim (~1.6%) is allowed if it adds no code. Next: b4.
- Q3 follow-up: CORE f31bba07 adds two write.rs lib tests (bumped lock width, kept_decimals SQLite only). CORE applied each of the 3 survivors by hand and confirmed a test fails. Merged; a shard rerun will confirm.

## M8 — SQLite b4 update (BENCH, 15 Dec)

- format_naive now collects chars instead of calling from_utf8_lossy (BENCH 9a7181620). Same size, about −4M Ir on c5. Suite and conformance are green, including reversed unordered selects.
- b4: loco runs 68.3k Ir per update vs raw 51.8k (+32%), yet takes 0.83x raw's wall time because of raw sqlx's per-statement thread handoff. The extra cost comes from `RETURNING <all columns>` on update. SQLite opens an ephemeral btree and page cache per call to serve it, and memset/malloc churn follows. Rails' `_update_row` sends no RETURNING and uses the affected-row count. Routed to CORE: drop RETURNING when every SET is a bind; return only the expression columns (lock, counters) otherwise.

## M9 — compile time and binary size (BENCH, 15 Dec) — MISS

Corpus pair (same 22 SPEC tests): B = loco-rs 1.4 + SeaORM 2.0.4, C2 = branch loco + loco-orm. Rust 1.98, -j2, cold, one run per cell.
dev clean 108.7 vs 141.1 s (1.30x); dev touch 2.07 vs 2.56 s; release clean 328 vs 411 s (1.25x); release touch 50.2 vs 102.6 s (2.04x); release stripped binary 26.0 vs 30.7 MB (1.18x).
loco-orm is behind on every row. These are whole-app numbers, and the loco-rs versions and features differ. Next: compile_time.py (ORM only) and a per-crate and per-function breakdown of C2's release rebuild.

## M10 — compile-time breakdown (BENCH, 15 Dec)

- ORM only (30 models): release clean 8.53 s vs SeaORM 9.09 s (tie). Dev, editing one model: 11.15 s vs 1.82 s (6.1x), and the edit costs as much as a clean build.
- Release, touch one model in C2: 102.6 s, all of it in the app crate (lib 69 s + bin 31 s). Codegen and LLVM dominate; macro expansion takes 0.23 s. In the lib's pre-optimisation IR (2.71M lines), loco-orm accounts for about 58%. It comes from generic async fns in write.rs and load.rs instantiated per model, plus their drop glue (280k lines). Routed to CORE (write.rs) and APPS (load.rs) as design-first work: non-generic cores behind thin per-model shims.
- Dev incremental: #[model] expansion is deterministic and edits stay local. Yet a field rename or an earlier text-offset shift re-runs typeck, borrowck and coherence on every model, while a type-only edit doesn't. Spans are suspected; the bisect continues (BENCH, then GEN).
- M10 dev-incremental culprit (BENCH): (1) A source-offset shift invalidates the whole file in rustc. This isn't specific to loco, and one model per file contains it. (2) Specific to loco: #[model] emits one marker struct per column with Clone/Copy/Debug impls. Renaming one changes the trait_impls_of sets for common std traits, which forces typeck and borrowck on every body (6–7.5 s vs 2 s, even split one model per file). Reproduced in a synthetic crate. Fix routed to GEN: one shared generic column ZST, with impls living in loco-orm.

## M11 — b4 after RETURNING-free update (565a7131c)

- SQLite b4 Ir per update: 68.3k -> 35.8k (-47.6%). Raw tuned: 51.8k -> 50.4k. Loco/raw Ir: +32% -> -29%.
- SQLite pinned b4 µs/op: loco 14.7 (was 18.7), raw 23.6, SeaORM 87.5. Unpinned: loco 51.5, raw 97.6.
- PG pinned b4: loco 114.8 (was 121.0). No regression; PG absolutes not comparable to M3 (cluster slower after restart).
- Range columns keep the read-back path.
- Details: BENCH.md M11, perf-hunt/m11-data/.

## M12 — dev incremental, one file per model (30 models, clean baseline)

- Comment edit 5.3 s; add-column 12.6 s. The earlier ~9-11 s came from a single-file harness, where span shifts re-check everything.
- Add-column cost is the trait-impl set changing (12 impls per plain column, 17 numeric). Trimming the count doesn't help; only zero new impls would.
- Generic `Col<..>` (S13) gives 3.6 / 7.5 s but rustc prints `Col<..>`/`__names` in its note/help lines. Not taken: diagnostics win. Add-column stays at 12.6 s.
- Like-for-like (BENCH M12, one file per model, -j2): dev comment loco 4.05 s vs SeaORM 1.41; add-column 9.81 vs 1.59; rename 8.73 vs 1.47. Release edits: loco 7.3-7.8 s vs SeaORM 8.4-8.6 s (loco faster). Dev column-edit gap ~6x remains: MISS.

## E3 — three-way app on PG16 (APPS A23, tree 3d089230d, oha 8 conns, 3x8 s)

| req/s (p99 ms) | Rails 8 | old Loco + SeaORM | new Loco |
|---|---|---|---|
| index | 465 (42.6) | 1575 (9.2) | 1906 (7.2) |
| show | 823 (25.0) | 2467 (6.3) | 3582 (4.4) |
| create | 467 (33.7) | 1703 (9.6) | 2283 (6.9) |

- New vs SeaORM: +21% / +45% / +34%. New vs Rails: 4.1x / 4.4x / 4.9x.
- Noise 17-28% on some Rails/new cells. Create includes 422s from repeated titles (bench artifact) on all stacks; new Loco 0.1% 409.
- Raw: e2e/three_way/{rails,sea,c2}_pg_v2.txt.
- E3 rerun on ee2a3b637 (A24): index 1891, show 3401, create 1981 req/s. The create drop vs 3d089230d is not in the ORM: A/B b3 Ir +0.15% (SQLite), PG b3 median 118.1 old vs 107.9 new (within 15-25% spread). Treated as VM noise.

## M13 — clean dev build profile (GEN, c4a4e8d86, measure only)
- Dev clean wall 59.0 s. loco-orm crate 29.4 s, critical-path tail. loco-orm-macros 6.2 s, off the tail. Dependencies ~30 s.
- loco-orm passes, all features (±3 s): total 30.7–33.9 s; coherence_checking 8.1–9.2 s; borrowck 7.4–8.5; codegen IR 5.3–5.8; LLVM 5.5–5.9; metadata 3.6–4.2; mono 2.6; expand 0.4.
- Feature bisect: sqlite-only 25.8 s, pg-only 27.0, both 29.6, default 30.7. Coherence, typeck and borrowck are core-crate costs; the drivers add ~3–5 s of codegen.
- Expanded size: 139.8k lines, 4,638 impl blocks, ~60% from derives (Clone 490, Debug 459, PartialEq 297, Eq 229, Copy 186). Source impls are concentrated in load.rs 141, expr.rs 121, pg_value.rs 102, types.rs 78.
- Lead: trim derived impls on internal types and fold the per-type impls. The load.rs and exec de-genericisation already in flight touch the biggest files. Coherence isn't attributed per impl yet.
- M13 bisect (scratch copy): coherence stays at 7.6–9.3 s after cutting whole trait families, all 544 derives, or every impl in any one file. In rustc 1.98 the pass includes crate-wide WF checking, so the cost is flat across ~4.6k items. No >1 s source cut exists in the macro/model area. Closed. Clean dev wall only drops as the item count shrinks (the CORE/APPS de-genericisation).
- M13 derives in user models: ~45 derived impls per model (mostly Copy/Clone/Debug on marker structs). Stripping them leaves the bench-models coherence pass at 2.3→2.4 s, no gain. Dropped.

## M14 — de-genericisation, first steps (15 Dec)
- APPS load.rs stage 1 (dd6889bb8): C2 lib IR 1.694M→1.663M lines (−1.8%). Ir on SQLite: c1 −0.12%, c2 −1.30%, c3 −0.02%, b5 −0.67%. Wall within noise.
- CORE step 1, erased executor in record delete (1dc290eda): delete_body 37.7k×9 → 12.5k×3 lines; c2 total −3.4% including APPS stage 1. SQLite b3/b4 Ir −0.6/−0.2%. PG b3/b4/b5 over 10 passes: −0.8/−0.9/+1.3%, inside the IQR.
- APPS load.rs stage 2 (0305a8615): IR −16.3k (stages 1+2 −47.0k, −2.8% on the C2 lib). c1–c3/b5 Ir within +0.54% of 51aa539e7. Conformance 8865/0, plain and reversed.
- CORE step 2, insert (rework 56e2af037): the hot insert stays typed and the callbacks are erased. SQLite Ir b1 −0.82%, b3 +0.70%, b4 −0.27%; c6 wall −1.9%. The first cut (all erased) was b3 +2.6% Ir and c6 +8% wall, rejected.
- New op c12 (eager_load has_many under limit, 20 posts / 60 comments): stage 2 is flat (Ir −0.18%). Across stacks on SQLite, pinned: loco 97 µs, raw sqlx 151, SeaORM 201. The PG cross-stack comparison is too noisy on this machine.
- E3 rerun (A28, the C2 app regenerated on zen-cerf with GEN's generator fixes, PG16, same settings). New Loco req/s (p99 ms): index 2271 (6.0), show 3612 (4.0), create 2097 (8.1), with spreads of 11/8/14%. Against A23 that is +19/+1/−8%; only the index gain is clear. Against the A23 SeaORM and Rails cells: index 1.44x / 4.9x, show 1.46x / 4.4x, create 1.23x / 4.5x.
- CORE step 3, update (445f80e6): same split as step 2 for `update_in_with`. Ir b3 +0.62%, b4 +0.03%, c6 +0.20%.
- CORE step 4, transactions (b98618b6): one boxed `end_block`/`end_savepoint`. `transaction` 13,339 → 9,382 lines (×13 copies), −14.6k IR (−0.6%). Ir b3 +0.17%, b4 +0.25%, c5 −0.06%, c6 +0.55%, c7 +0.13%; wall ranges overlap.
- APPS load.rs stage 3 (977133ae3): one instance of each load core via `Erased`. C2 lib −33.3k IR (stages 1–3: −80.4k, −4.7%). Callgrind `nested` −1.0% vs original. Conformance 8865/0, plain and reversed.
- Totals: c2app IR 2,715,751 → 2,431,181 (−10.5%, includes merges between steps). Both lines closed: what remains is on hot paths the ≤2% Ir gate keeps typed (est. 0.2–0.4% left). Detail: perf-hunt/CORE.md §(F), perf-hunt/APPS.md §Phase 3 summary.

## BENCH: c5/c7 on SQLite (2026-12-16)

- P1 (own-connection reads) was already merged (D3804); this row's "blocked" status above is stale.
- Matrix (current tree, release, `BENCH_RAW_TUNED=1`, median of 3, loco/raw): before the fix, pinned c5 1.07 and c7 1.21; after it, pinned c5 0.97 and c7 1.04, unpinned c5 0.96 and c7 0.81. Every other scenario is below 1.0 in both modes. Data: `/home/user/orm-bench-work/ph/*.json`.
- Cause: `format_naive` built its `String` one char at a time (17M of 625M Ir in the c7 profile). It now copies the 26-byte buffer once.
- c7 pinned remains ~4% above raw (callgrind, per timed run: loco 243M Ir vs raw 232M). Remaining loco-only cost is spread out: `write::stored_row_into` 7.6M, `format_naive` 4.7M, `prepare` 3.8M, `bind_owned` 3.3M, `render::insert_owned` 3.2M, `InsertMany::statements` 2M. Raw pays 6M for chrono's `DateTime` encode instead of `format_naive`. No single item is worth a code change on its own.

## PG b2-b5 against raw sqlx, baseline on 0158f39cf (APPS, 16 Dec)

Harness: `loco-orm-bench` release build, `ORM_PG_URL` on the local PG16, client pinned with `taskset -c 0`, 3 passes, each value is the in-binary median (µs/op). The M2 binaries (`zen/`, `sqlx-raw/bench_pg`) are not on this box, so the M2 pair 1847 vs 1743 was not reproduced; this is the in-repo harness only. Absolute b5 here (8-9 ms) is not comparable with M2 (1.8 ms): different data shape and run.

| Op | loco-orm (3 passes) | raw sqlx (3 passes) | SeaORM |
|---|---|---|---|
| b1 | 57 / 57 / 59 | 63 / 76 / 68 | 150 / 155 / 153 |
| b2 | 191 / 173 / 183 | 229 / 233 / 250 | 280 / 284 / 272 |
| b3 | 152 / 158 / 157 | 319 / 303 / 307 | 351 / 377 / 388 |
| b4 | 138 / 119 / 130 | 263 / 214 / 297 | 347 / 286 / 420 |
| b5 | 9014 / 7912 / 8217 | 8954 / 8403 / 9377 | 9807 / 8680 / 9719 |

- b2-b4: loco-orm is below raw sqlx in every pass (b2 0.75x, b3 0.51x, b4 0.5x), so there is nothing to push down.
- b5: equal within noise (medians 8217 vs 8954; per-pass spread 14%). Not slower than raw on this harness.
- No loco-orm change made (net lines 0).

## PG full table, b1-b5 + c1-c9 (APPS, 16 Dec)

**Correction.** The M2 PG numbers above (b5 1847 loco vs 1743 raw, b2-b4 loco above raw) could not be reproduced. This section replaces them. On the same harness (the three bench crates, release, pinned to one CPU, PG16, fresh database per run, 3 passes) loco-orm is at or below raw sqlx on every row except c7, which is a tie within noise.

Times are µs per op, one value per pass, then the median. c5 is per batch of 1000 rows, c7 per batch of 100. Last column is loco-orm median over raw sqlx median.

| op | loco-orm | raw sqlx | SeaORM | loco/raw |
|---|---|---|---|---|
| b1 | 58 / 59 / 66 (m 59) | 118 / 111 / 142 (m 118) | 240 / 244 / 283 (m 244) | 0.50 |
| b2 | 194 / 246 / 223 (m 223) | 367 / 417 / 433 (m 417) | 469 / 542 / 596 (m 542) | 0.53 |
| b3 | 157 / 173 / 195 (m 173) | 448 / 351 / 450 (m 448) | 580 / 590 / 650 (m 590) | 0.39 |
| b4 | 138 / 131 / 137 (m 137) | 346 / 257 / 365 (m 346) | 563 / 579 / 632 (m 579) | 0.40 |
| b5 | 2086 / 2167 / 2522 (m 2167) | 2325 / 2836 / 2818 (m 2818) | 4022 / 3869 / 4091 (m 4022) | 0.77 |
| c1 | 2136 / 1978 / 2519 (m 2136) | 2242 / 2325 / 2202 (m 2242) | 3446 / 3722 / 3663 (m 3663) | 0.95 |
| c2 | 1204 / 1279 / 1491 (m 1279) | 1586 / 1513 / 1522 (m 1522) | 2116 / 2002 / 1946 (m 2002) | 0.84 |
| c3 | 847 / 814 / 1017 (m 847) | 1209 / 973 / 1236 (m 1209) | 1450 / 1632 / 1584 (m 1584) | 0.70 |
| c4 | 450 / 403 / 456 (m 450) | 757 / 701 / 722 (m 722) | 797 / 879 / 756 (m 797) | 0.62 |
| c5 | 13247 / 13068 / 21436 (m 13247) | 18190 / 18552 / 18272 (m 18272) | 19722 / 16647 / 20479 (m 19722) | 0.73 |
| c6 | 234 / 197 / 185 (m 197) | 405 / 371 / 498 (m 405) | 532 / 622 / 630 (m 622) | 0.49 |
| c7 | 2695 / 5813 / 2944 (m 2944) | 2732 / 3026 / 2881 (m 2881) | 2927 / 6671 / 3043 (m 3043) | 1.02 |
| c8 | 616 / 909 / 1065 (m 909) | 943 / 989 / 954 (m 954) | 1299 / 1380 / 1310 (m 1310) | 0.95 |
| c9 | 63 / 83 / 67 (m 67) | 138 / 114 / 116 (m 116) | 233 / 328 / 280 (m 280) | 0.58 |
| c10 | 133 / 173 / 190 (m 173) | 268 / 244 / 275 (m 268) | 416 / 406 / 441 (m 416) | 0.65 |
| c11 | 68 / 79 / 78 (m 78) | 144 / 124 / 113 (m 124) | 252 / 270 / 235 (m 252) | 0.63 |

Command, to re-run (PG with a role `orm`/`orm` that can create databases; `su postgres` is used to drop/create the per-run databases):

```sh
T=/home/user/orm-bench-target
for p in loco-orm:zen sqlx-raw:sqlx-raw sea-orm:sea-orm; do
  bash scripts/orm/cargo.sh build --release --bins \
    --manifest-path research/orm-eval/${p%%:*}/Cargo.toml --target-dir $T/${p##*:}
done
bash research/orm-eval/perf-hunt/pg-table.sh /tmp/pgtable      # 3 passes, taskset -c 0
python3 research/orm-eval/perf-hunt/pg-table.py /tmp/pgtable   # prints the table above
```

Notes: the raw-sqlx b2-b4 values here (367/448/346) are higher than the in-repo `loco-orm-bench` harness gave earlier (229/319/263), so ratios differ by harness; both put loco-orm at or below raw. c10 and c11 are included in the table. Rails ActiveRecord is not in this run (no Ruby/pg gem here). No loco-orm code changed for this section.

## Profile of the engine-bound cells (callgrind, client process, release)

Cells profiled: SQLite b3 insert, b4 update, b5 eager; PostgreSQL b1, b2, b5. Instruction counts are per-op deltas between a low and a high iteration run, so setup (connect, seed, statement prepare) is excluded.

| Cell | client instr / op | Where it goes | Verdict |
|---|---|---|---|
| sqlite b3 | 49k | `sqlite3_step` 48.2M of 50.1M inclusive (about 95%); WAL checksum/frame lookup inside it | engine-bound |
| sqlite b4 | 26k | `sqlite3_step` 22.3M of 23.3M inclusive (about 95%); `format_inner` 4.8% | engine-bound |
| sqlite b5 | 6.7M / iter | `sqlite3_step` about 40%; `Post::__from_row` 17%; malloc/free about 9% | engine plus decode |
| pg b1 | 23k | one round trip; client side is a small slice | network/server-bound |
| pg b2 | 663k (6.6k/row) | `__from_row` 42% of `fetch_models`; `String` decode + `get_string` 7% | network/server-bound |
| pg b5 | 7.8M / iter | `Include::load_with` 89%, `__from_row` 20%, string decode 12%, `binary_cell` 8% | network/server-bound |

Fixed cost, not per-op: PostgreSQL connection setup (SCRAM sha256) is 85.6M instructions per process, 58% of a short pg_b1 profile.

Code candidates, in order: N1 text decode (`get_string` / `SqlType::decode`), N2 PostgreSQL `binary_cell`, N3 `format_inner` in SQL building on the update path, N4 `Mutex::lock_contended` in the SQLite direct path. Each is worth a few percent of client CPU and under 5% of a ratio on PostgreSQL; none changes the engine-bound verdict. They supersede the earlier c2/c3/c5/c9/c10 items.

### Bench change: content checks moved out of the timed loop

b2 and b5 used to run `Sums::assert_seeded` (and, in b5, `users_sum`) inside the timed loop for loco-orm and raw sqlx, about 21-25% of b5 client CPU; sea-orm and diesel only checked counts. The loop now keeps the last result and runs the full check once after the clock stops (`timed_then!`), for every contender. The cheap structural asserts (row counts, first id) stay in the loop.

5 passes, medians, SeaORM / loco-orm (min-max) [loco-orm / raw sqlx]:

| | b1 | b2 | b3 | b4 | b5 |
|---|---|---|---|---|---|
| SQLite | 43.4x (42.5-44.3) [0.06] | 14.2x (13.9-14.6) [0.06] | 5.0x (4.8-5.1) [0.15] | 8.6x (8.3-8.7) [0.15] | 2.9x (2.7-2.9) [0.37] |
| PostgreSQL | 1.32x (1.28-1.39) [0.91] | 1.47x (1.40-1.55) [0.76] | 2.55x (2.34-2.93) [0.40] | 2.50x (2.34-2.86) [0.45] | 1.10x (1.05-1.11) [0.96] |

Microseconds per op (loco-orm / SeaORM / raw sqlx): SQLite b1 2.0/86.0/31.9, b2 31.8/447.5/532.7, b3 17.9/89.2/116.7, b4 10.0/85.8/66.1, b5 2089/5924/5685. PostgreSQL b1 55.6/73.3/62.5, b2 142.8/209.3/187.9, b3 140.4/360.6/325.1, b4 116.2/316.8/256.4, b5 11022/12050/11514.

Provenance of this 5-pass table:

- Build: `4c2bd6f1f` (bench code) on integration `3cf76f883`; `loco-orm/src` is the `3cf76f883` tree. The binary was built from that tree plus a rustfmt-only reflow of three bench files. Release mode: `cargo +1.98 build --release -p loco-orm-bench`; every pass reports `debug_build: false`.
- Command, run 5 times in a row, one JSON per pass: `ORM_PG_URL=postgres://orm:orm@localhost/orm_test loco-orm-bench --only loco-orm,sqlx,sea-orm --out pN.json`. No `taskset`; 4 vCPU VM, local PostgreSQL 16 on the same host.
- `ORM_BENCH_SQLX_DEFAULTS` was unset, so all three contenders use the same connection settings (D226: WAL, `synchronous=NORMAL`, row buffer 50, no ping per acquire on PostgreSQL). The `sqlite` description string inside these five JSON files still says sqlx runs `synchronous=FULL`; that text was stale (fixed in `loco-orm-bench/src/main.rs`) and does not describe what ran. Passes from this commit on also record `sqlx_defaults`.
- Raw data: `research/orm-eval/perf-hunt/b5-5pass-4c2bd6f1f/p1.json` to `p5.json`. The medians above are the median over the five per-pass medians.

How to read the SQLite columns: loco-orm uses its own direct SQLite driver (`loco-orm-sqlite-ffi`), not sqlx. Its SQLite lead over raw sqlx (about 16x on b1, loco-orm / raw sqlx = 0.06) comes mostly from that driver, not only from the ORM layer. Compare SQLite ratios against SeaORM or raw sqlx as "loco-orm as shipped", not as "ORM overhead". On PostgreSQL loco-orm uses sqlx underneath, so there the ratios are close to 1 and show the ORM layer alone.


- Size: migrate/schema.rs `singular()` (about 100 lines) replaced by `loco_inflector::singularize` (`0e15dcbb0`, F6 -99). The old rules gave `statu_id`, `bu_id`, `analysi_id`; Rails gives `status_id`, `bus_id`... i.e. the shared inflector is the Rails-correct one. No corpus app, template or generator output relied on the old forms (grep for the 10 affected stems found none).
- SQLITE through/decode (f60b1f3e): walks keep keys by position (no per-level bind clones), fetched chunks spliced, sqlite getters inlined. Callgrind Ir/op vs base (floor): c2 411.6M → 377.9M per 2 runs, −8.2% (266.0M); c3 217.5M → 210.2M, −3.4% (150.1M); c5 185.5M → 179.0M, −3.5% (165.0M); b2 532.3k → 511.9k/op, −3.8%. Wall, 10 paired runs, taskset cpu 0, median loco/floor: c2 1.67 → 1.52, c3 1.54 → 1.57 (noise, range 1.16–2.03), c5 1.47 → 1.52 (noise, range 1.25–2.05), b2 1.42 → 1.43. F6 net 0.
- SQLITE c3 move-out and c5 insert rows (dd443f65, `load::morph_take`, `stored_row_hinted`), timed 19 Dec: polymorphic rows are moved out of the key map when each key was asked for once; insert rows are sized from the last shape's width. Callgrind Ir/run: c3 210.3M → 196.6M (−6.5%, floor 150.1M), c5 179.8M → 179.9M (the c5 gain is page faults, not Ir: minflt 12371 → ~9450). Wall, 10 paired runs, `taskset -c 0`, median loco/floor, before = 704dc6fc, after = 3700d2cd: c2 1.59 → 1.52 (range 1.30–1.80 / 1.34–1.72), c3 1.56 → 1.45 (1.23–1.69 / 1.33–1.56), c5 1.51 → 1.34 (1.36–1.60 / 1.18–1.49), b2 1.42 → 1.45 (noise). A second run of the after binary gave c2 1.60, c3 1.42, c5 1.39, b2 1.43, so the run-to-run spread is about ±0.08.
- SQLITE c2/c3/b2 hash and cell (this change): `BindKey` hashes an integer key as one word (the width folded into the top bits; derived `Hash` took three steps) and `DirectRow::cell` is `#[inline(always)]` with its error text in a cold function (it was a call per cell). Ir/run vs 3700d2cd: c2 377.5M → 373.4M (−1.1%), c3 196.6M → 191.6M (−2.5%), b2 511.9k → 504k/op (−3.1%), c5 unchanged. Wall, 10 paired runs, median loco/floor: c2 1.60 → 1.53, c3 1.42 → 1.40, c5 1.39 → 1.44 (noise: c5 Ir is identical), b2 1.43 → 1.40. Whole-serial callgrind (b1–b5 and the hooked variants) 20.29G → 20.00G Ir (−1.4%); paired wall for find/create/update vs 3700d2cd, 10 and 15 pairs: find 1.00 / 0.98, create 1.04 / 1.03, update 1.03 / 1.00 (every range spans 1.0; those paths are not touched).
- SQLITE c2 tried and dropped: (1) `hop_rows` moving each target row out on its last use instead of cloning. The tags are shared (about 20 distinct rows for 200 attachments), so only 20 of 200 String clones went away and the extra position vectors cost more: c2 373.4M → 377.0M Ir. (2) The `walks` cache keeping `Vec<BindKey>` instead of `owners.to_vec()` (drops 100 `Bind` clones per walk): c2 373.4M → 373.0M, 0.1%, not worth the lines.
- SQLITE c2 leads left (per run, 373M Ir, floor 266M): 639 allocations per op, about 50M Ir with their frees (`get_string` 220, `String::clone` of shared tag rows 200, per-owner group vectors in `Include::load_erased` 102); sharing a tag row between owners would need `Arc` in the model or a typed identity map. `HashMap<BindKey, ()>::insert` is 5.4M and did not move with the cheaper hash, so it is table growth and probing, not hashing: the `Plan::add_tagged` set could be skipped for a first, key-unique ask. `ReadConn::query` cell copy 14.6M, `parse_naive_fast` 7.7M (already word-at-a-time), `i64` decode 6.8M, `Rows::get` 4.5M (not inlined across the crate boundary).
- SQLITE c2/c3/b2 round 2 (19 Dec, on `ca9ab7b1`): (a) preload vectors and maps sized up front (`distinct_by`, `split_pool`, the `plan_hops` key list, `hop_rows` items, the `groups` and `last` maps of `load_erased`): they were collected from `filter` iterators, so each grew by doubling (40 grow events per op in c2). c2 373.4M → 365.2M Ir/run (−2.2%), c3 and b2 unchanged. (b) `Rows::get` is `#[inline(always)]` and `get_string` copies a direct text cell straight into a `String`: c2 365.2M → 361.5M, c3 191.5M → 189.0M, b2 50.4M → 49.3M/op (504k → 493k). (c) `Plan::add_distinct` (the one caller, `plan_hops`, passes keys that are already distinct): a new entry takes them without a hash insert each, and its set is built only if a second ask merges in; `Plan::add` removed. c2 361.5M → 356.8M (−1.3%). Together c2 377.5M → 356.7M (−5.5%, 1.34x the 266M floor), c3 196.6M → 189.0M (−3.9%, 1.26x), b2 511.9k → 493k/op (−3.7%), c5 179.9M → 180.0M. Wall, 10 paired runs, median loco/floor: c2 1.46 (1.36–1.69), c3 1.41 (1.09–1.45), c5 1.42 (1.34–1.87), b2 1.30 (1.11–1.41). F6 +0.
- Round 2 tried and dropped: (1) per-owner group vectors in `load_erased` replaced by one slot array chained per key (saves 100 allocations per op): c2 365.2M → 367.8M, the `Option` moves of large rows cost more than the allocations. (2) The walks cache holding its owners as integers instead of cloned `Bind`s: c2 356.8M → 356.3M (0.1%), not worth about 40 lines; the 380 `Bind` drops per op are spread over `walk_stages`, `hop_rows` and the plan entries, not the cache.
- Find/create/update check for round 2 (sqlite and PostgreSQL, callgrind of the whole b1–b5 run, loco-orm client side only, 3700d2cd binary vs this one): sqlite total 20.29G → 19.76G (−2.6%); inclusive Ir `Handle::direct` +0.05%, `insert_in_with<Post>` −0.37%, `update_in_with<Post>` +0.03%. PostgreSQL total 16.344G → 16.271G (−0.45%); `__fetch_first` (find) −0.30%, `insert_in_with<Post>` −0.76%, `update_in_with<Post>` −1.69%, and `fetch_models<Post>` (b2's list) +0.8%, which shares no changed code (it is sqlx and tokio scheduling noise). Sqlite paired wall, 15 pairs, 3700d2cd vs this one, median ratio: find 0.99, create 0.995, update 1.006.
- c2 leads left (356.7M, floor 266M): 639 allocations per op (`get_string` 220, clones of the shared tag rows 200, per-owner vectors 102), `ReadConn::query` cell copy 14.6M, `parse_naive_fast` 7.7M, `i64` decode 6.8M.

## PostgreSQL N1-N3 client CPU (dc6148f8, 19 Dec)

Callgrind per-op Ir (base → after), 10 paired wall-clock runs `taskset -c 0`, median of paired ratios after/base:

- N2/N1 int decode: `get_i64`/`get_i32`/`get_i16` and `get_key` read int2/int4/int8 straight from the binary cell (one `binary_cell`, no sqlx `try_get` type check, no uppercase type-name alloc). b2 476,392 → 464,728 Ir (−2.4%), b5 5,470,945 → 5,363,507 (−2.0%). Wall: b2 0.969 (9/10 faster), b5 0.926 (9/10).
- Bind buffer: `prepare` reserves `PgArguments` for the bind count and size before encoding. b3 29,863 → 29,179 Ir (−2.3%), b4 28,251 → 27,676 (−2.0%). Wall b3 0.976, b4 1.024: inside noise, both server/network-bound.
- Combined: b2 −2.4%, b3 −2.1%, b4 −1.9%, b5 −2.2% Ir. `binary_cell` itself is at its floor: sqlx `try_get_raw` clones the column type info and offers no borrow-only path.
- N3 `format_inner` on the PostgreSQL update path is the bench's own seeding `format!`, not ORM SQL building; nothing to cut in `render/`.

- c12 (`eager_load` has_many, 20 posts × 3 comments, joined): `group_parents` reads the single primary-key cell and decodes each parent only on its first row (Rails `parents[key] ||= instantiate`); `get_key` reads binary int keys from the one raw value; `load_rows_of` builds per-target row lists only for nested joined loads, moves targets and values instead of cloning, and computes the presence key columns once. 729,272 → 560,678 Ir/op (−23%); raw sqlx 523,141.
- c1/c7/c8 client CPU is already below raw sqlx (Ir/op loco vs raw: c1 4,005,313 vs 5,107,319; c7 628,247 vs 759,223, including the untimed insert; c8 20,657 vs 50,845). c7 and c8 send the same single prepared statement as raw (c8 binds the threshold, raw inlines `5`); their wall gaps are not ORM client work.

## e46: SQLite cells against the floor, `exists` future size, PostgreSQL c12 (19 Dec)

Base `86a397e3`, after `050281b5`. Bench: `research/orm-eval/loco-orm` `bench` (BENCH_MODE=extra / serial) against `research/orm-eval/sqlx-raw` `bench_floor` (SQLite C API) and `bench_extra` (raw sqlx); each tree built release with its own `CARGO_TARGET_DIR`. Ir/op = callgrind delta between BENCH_OPS_RUNS=1 and 3. Wall = 10 paired runs, `taskset -c 0`, median loco/floor (the gate run was using CPUs 1-3, so the ranges are wide).

- Where every SQLite cell stands on `86a397e3` (wall, loco/floor): c1 1.13, c2 1.39, c3 1.39, c4 1.04, c5 1.31, c6 1.41, c7 1.62, c8 1.08, c9 2.40, c10 1.73, c11 1.75, c12 2.05; serial b1 1.48, b2 1.39, b3 1.11, b4 1.22, b5 1.14. c2, c3, c5 and b2 (the e38 cells) are now under 1.5.
- **Win: `exists` future (050281b5).** c9 (`exists`) spent about 18.6k of its 29.9k Ir/op in `memcpy`: moving a large future (in `on_scope` and at every `.await` in the caller). `exists_rows` embedded the `count_rows` future (set operations only), and `disabled::resolve`, which every count, exists and read awaits, embedded the `next_ids` fetch (`disable_joins` only). Both are now boxed (`Box::pin`) on their rare path. Ir/op base → after: c9 29,939 → 13,452 (−55%), c11 18,125 → 17,802 (−1.8%), c10 144,275 → 144,043, c8 399,676 → 399,428, c1 4.328M → 4.323M, c2 1.7766M → 1.7790M (+0.13%), c3 939.9k → 943.3k (+0.36%), c12 738.1k → 738.3k, c6 65,646 → 65,659, b2 486,410 → 486,146, c5 flat. Wall c9 vs base, 10 pairs: 0.94 (0.91–0.96), 1.97 → 1.84 µs; c9/floor 2.40 → 2.09. The large Ir drop gives a small wall gain because the copy is `rep movsb`, cheap per instruction. find/create/update (`ext_cg`, 2200 vs 200 iters) base → after: SQLite 12,208 → 12,170 / 61,456 → 61,458 / 43,551 → 43,481; PostgreSQL 18,088 → 18,235 (+0.8%; find does not reach the changed code, sqlx/tokio noise) / 30,330 → 30,342 / 40,647 → 40,614. F6 +2.
- **SQLite c12 (`eager_load` + limit), 2.05x, not closed.** Rails' SQL for this is two statements: the `DISTINCT` id select over `posts LEFT OUTER JOIN comments` under the limit, then the joined select narrowed to those ids. The floor's c12 runs the preload shape instead (posts, then comments `IN (...)`, no join). `sqlite3_step` alone is 318.7k Ir/op for loco vs 207.2k for the floor (1.54x), so the engine work for Rails' SQL is already over 1.5x the floor's plan before any ORM code runs. Client side: 419k vs 161k Ir/op (`ReadConn::query` cell copy, `memcpy`, malloc, `group_parents`). Changing the SQL would break Rails parity, so this cell needs a like-for-like floor (the floor running the same two statements) before its ratio means anything.
- **c9 / c11 / c10 still over 1.5x.** These are 1–12 µs ops where the fixed per-statement cost (render, scope, row construction) dominates: c9 13.4k vs 5.5k Ir/op, c11 17.8k vs 9.9k. c11's remaining `memcpy` is about 3k Ir/op (the `find_by` future); not chased here.
- **PostgreSQL nested loads (goal b).** Pinned, 3 passes, new binary vs raw sqlx `bench_extra`: c1 1.24, c2 0.89, c3 0.92. The "about 2x" is c12: loco 841 vs raw 229–388 µs in a full pass, but raw's c12 is the preload shape. Against raw's `c12b`, which sends the Rails two-statement SQL, 6 alternating isolated passes give loco 511–636 (median ~576) vs raw 517–714 (median ~572) µs: a tie. PostgreSQL's own statement log (log_min_duration_statement=0, 500 ops) gives server time per op of loco 0.335 ms vs raw c12b 0.389 ms. Loco's window select also carries the `LEFT OUTER JOIN comments` that Rails' `limited_ids_for` keeps, while raw's `c12b` leaves it out. Nothing to close in the ORM; the gap is the SQL shape Rails chose for `eager_load`.
