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
