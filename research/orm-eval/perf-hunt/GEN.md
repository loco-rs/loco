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

## S13 spike: zero impl blocks per column (branch `claude/orm-unit-gen-s13spike`, not for merge)

**Question.** G5 showed that any new impl block in the crate invalidates type check and borrowck of every body, so
add-column costs 12.3 s (30 models) / 19.5 s (20-model app) against ~5 s for a comment edit. Can a column add zero impl blocks?

**Design (one page).**

1. *A column is a value of one generic type defined once in loco-orm.* `pub type title = Col<Post, __names::title, 1>;`
   plus `pub const title: title = Col::new();` in the model module. `Col<M, L, const I: usize>` is a ZST with
   `Clone/Copy/Debug` written once. `L` is the existing impl-free decoy enum, `I` the column's position. A type alias
   and a const add no impl block. The struct, its derives, `impl Column`, the operand/ordered traits and the inherent
   `eq/ne/..` impl all go away (13 impls per numeric column today: derive x3, Column, operand, ordered, inherent, Add/Sub/Mul/Div/Rem,
   settable, willable, Assignable, is_set).
2. *Column data comes from one tuple in the existing `impl Model`.* `type Cols = (Rw<Ty0, Null0>, Rw<Ty1, Null1>, ..);`
   and `const COLUMN_NAMES: &[&str]`. `Nth<I>` for tuples (arity 1..=32) is implemented once in loco-orm and gives
   `impl<M: Model, L, const I: usize> Column for Col<M, L, I>`: `Type`, `Null`, `NAME = M::COLUMN_NAMES[I]`. Adding a
   column edits that existing impl; it adds none.
3. *Operations are generic inherent methods written once.* `Col::eq/ne/gt/ge/lt/le` and `Add/Sub/Mul/Div/Rem` are defined in
   loco-orm, bounded by the existing `Operand`/`Comparand`/`ArithRhs`. The per-column diagnostic traits become two
   shared traits `ColOperand<L, T, C, O>` / `ColOrdered<L, T, C, W, O>` whose `on_unimplemented` text uses the
   type-parameter placeholders: "column `{L}` is `{T}`; it cannot be compared with `{Self}`".
4. *Permissions (`__settable`, `__willable`, `Assignable`)* become a `Perm` marker in the spec entry
   (`Rw` / `Ro`) and one `impl Settable for Col<..> where spec.Perm: CanSet` in loco-orm.
5. *Required-column typestate keeps its per-required-column type slot* (a generic parameter on the `NewX` struct, so no impl),
   but the bound becomes `S_i: IsSet<__names::col>`, one trait in loco-orm: `impl<L> IsSet<L> for Set`. Its message reads
   "cannot create: required column `{L}` is not set".
6. *The normalize hook* (`#[column(normalize = ..)]`) becomes a const table `NORMALIZE: [Option<fn(Bind) -> Bind>; N]`
   on the model impl, applied by the generic `eq/ne` (`M::NORMALIZE[I]` is const, so the branch folds away).
7. *Rare columns keep today's expansion* (decimal `post`, SecureToken/SecurePassword/ResetsPassword, transients, morph):
   they pay their impls only when used. The plain column, which is nearly all columns, pays none.

**Errors name the column** through `{L}` (the decoy enum prints as `post::title`), never through the index.

**Public API changes.** `post::title` stops being a unit struct and is a type alias of `Col<..>` (the value
`post::title` and `Post::title` are unchanged). `Model` gains `type Cols` and `const COLUMN_NAMES`. User code naming
`post::title` as a type keeps compiling; a hand-written `impl Column for post::title` no longer can (none exists in the guide).

**Pass criteria (coordinator).** add-column incremental under ~6 s on the 30-model crate, and errors still name the column.

### S13 spike results (prototype emitted by the macro on the spike branch, not hand-written)

Deviation: the brief said "hand-write the expansion, no macro work". I emitted the new shape from the macro on this branch only (hand-writing ~30 models was impractical). No ui blessing, no merge. Plain columns only (`FieldInfo::spike_plain()`); normalize/decimal/secure_*/transient/morph columns keep the old per-column expansion.

Measured on the 30-model bench crate (`measure.py`, `cargo build`, same harness as baseline):

| | Spike | Baseline |
|---|---|---|
| release clean | 7.6 s | 11.0 s |
| dev clean | 8.9 s | 13.2 s |
| dev add-column (Item05) | 9.2 s | 12.3-14.5 s |

Same-harness `inc.sh` (`cargo rustc -Ztime-passes`): comment edit 8.6-9.0 s (baseline 11.1-12.2), add-column 9.2-9.9 s (baseline 13.2-13.5), last-column 9.75 s (baseline 12.7).

Verdict against the pass criteria:
- Clean builds fall 31-33%; add-column falls ~3.5 s and now sits at the comment-edit floor (9.2-9.9 vs 8.6-9.0). The per-column-impl invalidation is gone.
- Add-column is NOT under ~6 s. The floor is the remaining per-model fixed impls plus span-shift invalidation inside `#[model]` input (G2): a comment edit re-runs type check and borrowck in full.
- Errors keep the column name (see below), at the cost of a full module path in `{L}`.

Errors from the prototype (scratch crate against the bench models):
1. `Item05::name.eq(5)`: ``column `loco_orm_bench_models::item05::__names::name` is `String`; it cannot be compared with `{integer}` `` (E0277).
2. `Item05::new().item04_id(..).slug("x").create(db)`: ``cannot create the record: required column `...item05::__names::name` is not set``, label ``call `.…::name(..)` before `.create(..)` ``. One error per missing column. The label embeds the full path; it needs `{L}` to print the bare name (a decoy `Display` is not available in `on_unimplemented`).
3. `Item05::name + 1`: ``` `Col<Item05, name, 2>` cannot be combined with `{integer}` in arithmetic ``` (message changed: no longer a missing `Add` impl).
4. `Item05::new().hits("x")`: ``column `Col<Item05, hits, 5>` is `i32` and NOT NULL; it cannot take `&str` ``. Names the column; the index `5` is noise.

Open: the missing-column label and the full paths read worse than today's; the index in `Col<_, hits, 5>` is noise. Not fixed in the spike.
