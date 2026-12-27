# GEN perf-hunt log

Src: M = measured, R = read. Toolchain `+1.98`, no sccache, `loco-orm-bench-models` (30 models), 1 run unless noted.

## Baseline

| Item | Value |
|---|---|
| 1-column model, `-Zunpretty=expanded` | 1436 lines, 138 fns |
| 10-column model | 2947 lines, 266 fns |
| bench models, release clean (median of 3) | 11.0 s |
| bench models, dev clean (median of 3) | 13.2 s |
| bench models, dev incremental after adding a column to one model (median of 3) | 14.5 s |
| `-Ztime-passes` release | type_check 4.2 s, borrowck 3.5 s, coherence 3.15 s, expand 1.4 s, metadata 1.4 s (total 12.4 s) |

Per-model fixed blocks in a 1-column model: `XChanges<T>` forwarding wrapper ~380 lines, `NewX<State>` ~260, `LoadedX<L>` ~220, `impl Model` ~135, `mod x` ~200.

## Findings

| # | Area | Finding | Where | Src | Expected | Owner | Status / result |
|---|---|---|---|---|---|---|---|
| G1 | compile | Ceiling test: drop every `XChanges` forwarding method (~380 of ~3470 lines). Build time scales about linearly with expanded lines. | `gen_changes.rs` | M | ~10% | GEN | Measured, not kept: release clean 11.0 -> 9.8 s (-11%), dev clean 13.2 -> 11.6 s (-12%), dev incremental 14.5 -> 13.7 s (-6%). Moving the forwarders into generic code can win at most this. |
| G2 | compile | Editing one model gives no incremental benefit (14.5 s vs 13.2 s clean). Cause found: **span shifts**. Adding a line shifts the line numbers of every later `#[model]` call site, so every later model's expansion hashes differently and is rechecked. A same-length edit on one line (`hits: i32` -> `i64`, no shift) rebuilds in 5.1-5.6 s. Editing the last model (Item29) costs 12.5-15 s, the first (Item00) 18-20 s. `RUSTFLAGS=-Zincremental-ignore-spans` makes the line-shift edit 5.0-6.0 s (nightly-only flag, two rustc ICE dumps appeared on those runs, deleted). | bench models, rustc | M | 2.5-3x on every edit that adds or removes a line | GEN | Cause confirmed; no macro-side fix (call-site spans carry the position). Candidate levers: one model per module/file so shifts stay local (untested), and a nightly-only flag note in docs. Needs coordinator decision. |
| G3 | API | P8: `Model::into_change(self)`, owned, no clone. | `model.rs` | R | <1% | GEN | Kept. `at_features_b` asserts it equals `clone().change()`; clippy `-D warnings` clean. |
| G4 | compile | `&self` forwarders (`changed`, `is_changed`, `changes`, `will_save_change_to*`, `attribute*`, `association_changed*`, `morph_changed`, `validate`) could go behind `Deref` to `Changes<M,T>`. Consuming and `Self`-returning methods still need wrappers. | `gen_changes.rs` | R | ~3-5% | GEN | Not done: small win, and it widens the `ManyRows` surface. |

### G2 follow-up: one model per file (the layout apps use)

Same 30 models split into `src/m00.rs..m29.rs`, dev incremental, line-adding edit:

| Edit | Time |
|---|---|
| add a column to m05 / m00 / m29 / m05 | 12.3 / 12.3 / 12.3 / 12.3 s |
| add a comment line at the top of m05 (shifts only that file) | 5.6-5.9 s |
| same-length type edit in m05 | 5.3 s |

Per-file does not help an add-column edit (12.3 s, against 14.5 s in one file). Any edit that does not add a column takes about 5.5 s in either layout. So the first G2 explanation (line shifts across files) was only part of it: the cost is specific to adding a column, about 7 s more than a type edit, and under `-Zincremental-ignore-spans` it fell to 5-6 s in the single-file layout. One model's whole check is about 0.4 s clean, so 7 s means the new column's items invalidate neighbours' checks (relations reference each other), probably through spans on the changed model's tokens. Not yet isolated.

### G5 / S13: why adding a column costs ~7 s incrementally (cause isolated)

`-Ztime-passes` on the add-column incremental rebuild (30 models, warm deps): `coherence_checking` 3.2 s, `type_check_crate` 4.2 s, `MIR_borrow_checking` 3.9 s all rerun in full. rustc invalidates every body that selects a trait whenever that trait's impl list changes. Each new column adds about 8 trait impls: `Clone`, `Copy`, `Debug`, `TrivialClone` (derives on the unit struct), `Column`, `Assignable`, `__settable`, `__willable`, plus 5 `core::ops` impls for a numeric column.

Proof (dev incremental, warm, one appended item in `lib.rs`):

| Models | + `#[derive(Clone, Copy, Debug)] struct Dummy;` | + plain `struct Dummy;` | Difference |
|---|---|---|---|
| 30 | 10.3 s | 4.4 s | 5.9 s |
| 10 | 3.7 s | 1.8 s | 1.9 s |

The extra cost grows with the number of models, not with the size of the change.

| # | Area | Finding | Where | Src | Expected | Owner | Status |
|---|---|---|---|---|---|---|---|
| G5 | compile | The cost is **any new impl block**, not the std derives. On the 30-model crate (dev incremental, warm): a new plain `struct` costs 4.5 s; `struct` + `impl S { fn f() }` 10.6 s; `struct` + a new local trait impl 10.3-10.5 s; derive struct 10.3 s. Adding any impl block changes rustc's crate-wide inherent-impl or trait-impl map, which invalidates type check and borrowck of every body, and the cost grows with the number of models (30 models +6 s, 10 models +2 s). Each column adds about 25 impl blocks (derives, `Column`, operand and ordered traits, `__is_set`, `eq`/`ne` inherent block, arithmetic ops), so any partial reduction gives nothing: one impl is enough. | `gen_module.rs`, `gen_changes.rs`, `gen_consts.rs` | M | add-column incremental ~2x only if a column adds zero impl blocks | GEN | **Found, not fixed.** Both designs tried on paper fail the target: `Col<N>` and a named marker `Col<post::title>` still need a per-column impl (Spec data, per-column on_unimplemented operand traits, `__is_set` typestate, normalizer `eq`). Zero-impl columns need a full redesign of the generated surface (generic inherent methods in loco-orm, typestate without per-column traits, diagnostics from `{N}` placeholders). Not done in this phase. |

### Baseline (b): `loco new` rest/sqlite app, 20 generated models (+ users)

`loco generate model thingNN title:string! body:text score:int active:bool price:float label:string user:references` x20, one file per model, `+1.98`, dev profile, deps warm, app crate only (median of 2):

| Measure | Time |
|---|---|
| dev clean (app crate) | 24.3 s |
| dev incremental, add a column to one model | 19.5 s |
| dev incremental, comment line in one model file | 4.0 s |

Same pattern as the 30-model crate (G5): any edit that adds an impl block costs most of a clean build; edits that do not cost about 4 s. Release app-only was not isolated (one run with dependencies: 179 s).

## S13 as a real change: dropped (ui gate)

Built the generic `Col<M, L, G, J>` on the merged baseline (patch: `s13-wip.patch`; grouped `Cols` tuples of 32 to cover 100+ column models). Suites pass; `ui`: 92 of 352 cases differ (`s13-ui-diffs.txt`).
Not fixable inside the design: rustc itself prints `Self` in its own help/note lines ("the trait `ColOrdered<post::__names::title, .., Col<Post, post::__names::title, 0, 2>, ..>` is not implemented", "required by a bound in `Col::<M, L, G, J>::eq`"), so `Col<..>`, `__names` and the index reach the user whatever `on_unimplemented` says. The message line and the required-column label could be improved, but the gate (no `Col<..>`, `__names` or index anywhere) cannot be met.
Regressions: required-column label loses model and type; value-type errors name the column only inside `Col<..>`; "other types implement `Column`" suggestions replaced by unrelated `Projection` impls; `NoDefault: Default` and E0271 errors on some cases.
Measured benefit (spike, 30 models): release clean 11.0 -> 7.6 s, dev clean 13.2 -> 8.9 s, dev add-column 12.3-14.5 -> 9.2 s.
Status: dropped, code reverted. `kpi12_apps` `ar: None` failures reproduce on the baseline (oracle not available here), not caused by S13.

## Incremental floor (comment edit, 30-model bench crate, baseline) — measured
`cargo rustc -Ztime-passes`, dev incremental, one comment edited in models/src/lib.rs: 9.2 s total. type_check_crate 3.3 s, MIR_borrow_checking 2.7 s, coherence_checking 2.4 s, macro expand 0.9 s, resolve 0.2 s, metadata 0.6 s; codegen about 0 s. So the floor is front-end re-check of every body and impl (about 8.4 s), not codegen. A comment edit shifts spans, which invalidates everything the macro expansion touches (G2). Next: count impl blocks and fns per model (levers: fewer impls for coherence; fewer bodies for typeck/borrowck).

### Floor, one model per file (baseline, 30 models split into m00..m29, `pub use` at root; edits in m05.rs)
| Edit | Single file (lib.rs) | One model per file |
|---|---|---|
| comment | 9.2-9.5 s | **3.6 s** (typeck 0.28, borrowck 0.14, coherence 0.22, expand 0.83) |
| add column | 9.2-9.9 s | **7.5 s** (typeck 3.6, coherence 2.7, borrowck 0.83, expand 0.78) |
The single-file layout inflated the comment floor (span shifts re-check every later model). The add-column cost is not a span effect: it is the G5 effect (new ADTs/impls change the trait-impl set), so only fewer per-column items cut it. Real apps keep one file per model, so the comment floor is ~3.6 s, not 9 s. SeaORM 1.8 s: its layout is not recorded in this repo (research/orm-eval/sea-orm has users.rs/posts.rs), so same-layout is unconfirmed here.

### Correction: the "one model per file" rows above were measured with S13 code in the tree
A `git checkout -- <paths>` restored the staged S13 files, not HEAD, so the table labelled baseline was S13. The S13 sources were also committed by mistake in 106731717 and removed in b68950807. True baseline, same split (30 files, edits in m05.rs):
| Edit | Baseline, one file | Baseline, one model per file | S13, one model per file |
|---|---|---|---|
| comment | 9.5-12.2 s | **5.3 s** (expand 1.2, coherence 0.36, typeck 0.41, borrowck 0.21) | 3.6 s |
| add column | 13.2-13.5 s | **12.6 s** (typeck 4.1, borrowck 3.7, coherence 3.1, expand 1.1) | 7.5 s |
The add-column path (G5) is the large cost in real layout; S13 removed about 40% of it.

### Impls and fns per column (true baseline, Item05 module, 10 columns; `-Zunpretty=expanded`)
Whole `item05` module: 3641 lines, 159 impl blocks, 316 fns. Per plain column: derive Clone/Copy/Debug (plus `unsafe impl TrivialClone`, 4 impls), `Column`, `__<col>_operand`, `__<col>_ordered`, inherent `impl <col>` (eq/ne/gt/..), `__settable`, `__willable`, `Assignable` = 12 impls; numeric columns add `Add/Sub/Mul/Div/Rem` = 17. Every one is a new impl in the crate's trait-impl set (G5).
G5 cost is per *change of the impl set*, not per impl: removing impls per column does not change add-column time unless the count reaches zero (the 4.5 s vs 10.5 s proof: one new impl costs the same as many). Cheaper cuts that keep ui unchanged: skip `TrivialClone` by writing Clone/Copy by hand (-1 impl/col); merge `__settable`+`__willable` (-1/col); neither moves add-column time. The only route to ~7.5 s (30 models, one file each) is zero impls per column, i.e. S13's generic `Col`, which fails the ui gate because rustc prints `Self` in its own help/note lines.
Also re-checked `kpi12_apps` on clean HEAD: same `ar: None` failure, so it is the environment (no oracle), not a code issue.

## G4 / NewX shrink ceilings (30-model bench crate, baseline in the same session)

| Experiment | Expanded lines | Release clean | Dev clean | Dev add-column |
|---|---|---|---|---|
| Baseline | 113,546 | 10.2 s | 12.0 s | 13.6 s |
| G4 ceiling: all 15 `&self` XChanges forwarders removed | 110,366 (-2.8%) | 9.8 s | 12.0 s | 13.1 s |
| NewX: Unset/Set setter impls merged into one impl per column | 111,609 (-1.7%) | 10.3 s | 12.0 s | 13.6 s |

Both are inside the 1.3x tie band on every wall-time metric. Not shipped (G4 would also widen the surface through `Deref`).

LoadedX (read, not built): about 250 of 3,641 expanded lines in Item05, 13 pub fns and about 8 trait impls, mostly thin delegation over `L`. The only real shrink is a generic `Loaded<M, L>`, the same move as S13, which prints `Loaded<..>` in rustc's own labels and breaks the ui gate. Ceiling under about 7% of lines. Not pursued.

## F4: SQLite 10x vs SeaORM, re-measured on the current tip

Pinned (`taskset -c 0`), medians of 5-6 runs, `loco-orm-bench --profile` (b3/b4) and the research bench (c11). Same VM, noisy while other builds ran; ratios are good to about 10%.

| op | loco-orm us | SeaORM us | raw sqlx us | SeaORM / loco | 10x needs |
|---|---:|---:|---:|---:|---:|
| b4 update one column | 11.2 | 185 | 25.5 | 16.5x | met |
| b3 insert | 19.8-21 | 185 | 46 | 8.8-9.3x | <= 18.5 us |
| c11 find by indexed column | 3.5 | 30.7 | | 8.8x | <= 3.07 us |

- b4 cleared 10x once the RETURNING-free update landed. F4-gap's 9.9x predates it.
- b3: 50k instructions per op against 140k for raw sqlx. loco-orm's own code is about 3% of that; about 30% is SQLite's WAL commit path (walFindFrame, walChecksumBytes, walIndexAppend, memset). Only the checkpoint setting moves wall time: `wal_autocheckpoint=0` 16.0 us, `10000` 17.1 us, default 19.8 us. That is checkpoint deferral (a 3000-insert pass never reaches 10000 frames), not less work, so it is not a fair win.
- c11: 19.0k instructions per op, of which SQLite is about 6k. Identifiable client costs per op: `Hooks::tag` substring search 269, SipHash of the render-cache key (4 hashes per op) 185, `from_utf8` of text cells 315, the by-value model move in the caller about 665 (memcpy). That is about 4% of instructions for the first three, well short of the 12% gap. No small ORM-side cut reaches 10x for c11 or b3.

### c11 client breakdown by function (callgrind, per op, inclusive; N=2000 vs 6000 difference)

Total 19.0k instructions per `find_by` on the indexed email column (research bench, release, SQLite). Not all of it is ORM:
4.3k is outside `find_by` in the bench loop (2 by-value moves of the `User` 1.3k, dropping it 1.2k, building the email with
`format!` 0.6k, loop). Inside `find_by` (14.75k):

| part | instr | what is in it |
|---|---:|---|
| SQLite `sqlite3_step` | 6.7k | the engine: VdbeExec 6.5k, index seek 1.3k, WAL read-lock/begin-trans about 1.5k |
| `ReadConn::query` minus step | 3.7k | self 742; prepared-statement lookup 520 (hash + 211 in memcpy); 19 memcpy calls 250; 4 `Vec` grow calls (2 alloc, 2 realloc) about 450; pthread mutex 310; `sqlite3_bind/column_*` calls about 500 |
| `Handle::direct` + `try_direct` | 0.9k | self 450; pool take/give_back; `Arc<Rows>`; the `Vec<Row>` |
| `Db::__fetch` | 1.4k | `Hooks::tag` substring search 590 (`StrSearcher::new` 247, `next_match` 269); `note_prepared` 51; `fetched` 29 |
| `fetch_statement` | 1.9k | `Label::with_retry` 450 (SipHash + `RandomState` 376); `Vec<Bind>` clone and rebuild 3 allocs; `Statement` drop; render of the `Cond` (2 `Node::binary` allocs) |
| `find_by` + `__from_row` | 1.4k | `decode_required::<String>` 490 (`from_utf8` 258), `DateTime` decode 460 (`parse_naive_fast` 233) |

Allocations: 14 per op, about 2.9k instructions (malloc 627, free 1,212 incl `_int_free` 784, wrapper 750). By site:
`ReadConn::query` Vec growth 4, `sqlite::text` 2 (a `String` per text cell), `Node::binary` 2, and one each for
`Vec<Bind>` clone, `Vec<Bind>` rebuilt with the limit bind, a `String` clone, `Arc<Rows>`, `Vec<Row>`, the statement, and the bench's own `format!`.

Distance to the target: 10x needs 3.07 µs, loco is 3.3-3.5, so about 12% of instructions (about 2.3k) must go. Cuts that
are visible in the table: tag scan and intern hash 0.8k (measured earlier: a patch for these two was not resolvable in
wall time), pre-sizing the query Vecs 0.45k, avoiding the `Vec<Bind>` clone/rebuild and the `String` clone 0.6k.
Together about 1.8k (9%), short of 2.3k, and the remaining items are decode (kept: `from_utf8` is needed because SQLite does
not guarantee UTF-8), the SQLite step, and the by-value model return. So c11 is client-bound but the named cuts land at about 9.3x-9.6x, not 10x.

## c11 tag/intern-hash cuts: measured, dropped

Callgrind per op (instructions at 3 runs minus 1 run of 5000 iterations, same binary otherwise):
base 18.96k; byte-scan `has_in_list_of_binds` plus Fx `LABELS` 19.80k (+0.84k, worse). A byte-wise
scan over a ~100 byte statement costs more than the two-way substring searcher it replaces, and the
`LABELS` hash is only about 0.4k of the 19k. Neither is near the 2.3k (12%) c11 needs for 10x, so the
cuts were not committed. An earlier wall-time check of the same patch was noise (3.40 vs 3.67 us).
