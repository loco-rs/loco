# M18 fix 3: where loco-orm's compile time goes (561625205 + 06db89b57)

Research only; no src changes. Toolchain 1.98, `RUSTC_BOOTSTRAP=1` for `-Z` flags in throwaway target dirs, `CARGO_INCREMENTAL=0`
(an incremental re-run only shows 11 s because the cache hides the front end), loco-orm built alone, nothing else running.
App feature set (what `loco-rs` enables for the sqlite starter): `sqlite yaml encryption fixtures msgpack`, no postgres.
No self-profile reader was available (`summarize` was not installed), so the front end is attributed by pass and by feature bisect, not per item; the codegen side is attributed per module with `cargo llvm-lines`.

## 1. Pass times, loco-orm alone (non-incremental)

| config | total | type check | coherence | borrowck | metadata | LLVM IR + opt |
|---|---|---|---|---|---|---|
| default features (sqlite+postgres+all) | 28.5 s | 11.3 | 8.5 | 7.2 | 3.7 | 2.9 + 3.2 |
| app set (sqlite + yaml/encryption/fixtures/msgpack) | 25.3 | 9.9 | 7.2 | 6.7 | | |
| `sqlite` only | 23.1 | 8.1 | 5.9 | 6.4 | | |
| `postgres` only | 25.7 | 10.3 | 8.0 | 6.1 | | |

(Under cargo's 4-way parallel build the same crate takes 49 s wall: 25.6 s front end, 23.3 s codegen; the alone-run is the cleaner front-end number.)
Macro expansion is 0.5 s of the 28.5. So the cost is type check + coherence + borrowck (about 27 s of nested passes), not macros.
Feature bisect: yaml/encryption/fixtures/msgpack cost 2.1 s, the postgres driver 2.5 s; the **core is 23 s** with every optional feature off, so feature gating is not the lever for the front end.

## 2. Macro stats (`-Zmacro-stats`): nothing big

Whole crate expands 148,780 lines (131,817 written). Biggest: derives (Debug 460 uses / 6,670 lines, Clone 504 / 7,104, PartialEq 300 / 4,547, Eq 229), `format!` 973 uses / 3,542 lines.
Largest hand macros: `column_values!` 511 lines, `getters!` 487, `column_types!` 424, `values!` 392, `pg_type!` x27 684.
About 5,740 impls after expansion (Clone 525, Debug 501, PartialEq 324, SqlType 82, Value 79, Operand 74, Within 58). No single macro is a hotspot; cutting macros buys under 1 s.

## 3. Codegen by module, `cargo llvm-lines` (app feature set)

985,327 LLVM IR lines in 34,022 function copies; the biggest single function is 2,153 lines, so it is spread thin, not one instantiation.

| module | lines | share | copies |
|---|---|---|---|
| migrate (schema 38.7k, reflect 28.4k, catalog 24.8k, schema_cache 13.7k, dump 12.4k, recorded 9.0k) | 160k | 16.2% | 4,647 |
| exec (instrument 40.3k, routing 40.2k) | 132k | 13.4% | 3,920 |
| driver (slots 58.6k, sqlite 13.8k, reaper 7.3k) | 92k | 9.3% | 3,138 |
| render (expr 44.7k, ddl 17.0k, select 11.3k, dot 8.7k) | 87k | 8.8% | 1,715 |
| alloc + core instantiations | 124k | 12.5% | 5,169 |
| ast | 61k | 6.2% | 2,591 |
| pg_value (compiled in a sqlite-only app) | 41k | 4.2% | 1,698 |
| types / error / fixtures / raw / load | 39k / 26k / 25k / 20k / 15k | 4.0 / 2.6 / 2.5 / 2.0 / 1.5% | |

Rule of thumb used below: loco-orm codegen is 23 s for 985k lines, so about 2.3 s per 100k lines (rough; LLVM time is not linear in lines).

## 4. Cuts, ranked (estimated seconds are of loco-orm's 49 s wall, which is on the critical path)

| # | item | cut | est. |
|---|---|---|---|
| 1 | `exec::instrument` + `exec::routing`, 80k lines (8%), generic over executor and closure | Keep the generic part a thin shim around a non-generic `dyn`/fn-pointer core, so each call site is not a 40k-line copy | 1.5-2 s |
| 2 | `driver::slots`, 58.6k lines (6%) from one `SlotPool<C>` with async closures | Outline the non-generic pool logic; only connect/ping stay generic | 1-1.5 s |
| 3 | Postgres-only code in a sqlite app: `pg_value` 41k lines, pg parts of `render::expr`/`ddl`, `migrate::reflect` pg paths (`pg_index` 1.2k lines alone) | `#[cfg(feature = "postgres")]` them; measured front-end cost of the postgres driver alone is 2.5 s, codegen is more on top | 2-3 s |
| 4 | `migrate` (160k, 16%): `reflect`, `schema_cache`, `dump` (54k lines) serve `db schema dump`/reflection, not the request path | Put behind a `schema-tools` feature that `loco-rs` enables only for the `cli` feature, or into a separate crate compiled in parallel (verify no app-runtime use first) | 2-3 s |
| 5 | Front end: coherence 5.9 s even sqlite-only, for about 6,000 impls | Hypothesis, not measured: overlap checking across the generic `SqlType`/`Value`/`Operand` families (82/79/74 impls with `where` bounds). Next step is a bisect: stub one family at a time and time coherence | up to 2-3 s if confirmed |
| 6 | `error` 26k lines (`Display::fmt` alone 1.4k) and `ast` derives (`DdlOp` clone 1.1k, `Node` eq 0.9k) | Hand-written `Display` via a table, drop `PartialEq`/`Clone` on AST types where not needed | 0.5-1 s |

Sum of the confident ones (1-4): about 6.5-9.5 s off loco-orm's 49 s (13-19%); with #5 confirmed, up to about 12 s. That is the loco-orm share only; it moves the cold build by the same amount because loco-orm is on the critical path.
None of this changes the model-edit loop (9.6 s), which is dominated by the app lib's metadata and monomorphization of the `#[model]` expansion (M18 report).

## What I did not establish

Per-item front-end cost (needs a self-profile reader), the real effect of any cut (nothing was changed), and whether `reflect`/`dump` are used outside CLI tasks.

## 5. Outcome of the cuts (measured afterwards)

Method: alternating base/patched builds in two worktrees with separate target dirs (`CARGO_INCREMENTAL=0`, `touch lib.rs`, app feature set, 5 pairs), compared on user CPU. Sequential base-then-patched runs drift by about 4 s on this box and are not usable; the alternating noise floor is about ±1.5 s CPU. A cut has to beat that to count.

| # | result |
|---|---|
| 3 | Done in a scratch tree, **no gain**. Moving the PostgreSQL operator traits, blanket impls and advisory-lock methods (about 1,400 lines of `pg_func.rs`) behind `#[cfg(feature = "postgres")]` gave base 33.2 s mean vs patched 33.3 s mean CPU (5 pairs). Not committed. The section 4 estimate of 2-3 s was too high: the operator traits are not instantiated by an app that does not use them, so they cost only their parse and item-collection share. |
| 1, 2 | **Dropped, not attempted.** `llvm-lines` shows the 40k (`instrument`, `routing`) and 58k (`slots`) lines are spread over hundreds of small items (at most 525 lines each: `BTreeMap` key instantiations, serde visitors, `Hooks` fns), so there is no single generic to outline. Expected gain at most 0.5 s each, under the noise floor, and the outlining adds lines. |
| 5 | **Hypothesis refuted, see below.** Nothing to cut. |
| 4 | Open, waits on confirmation that nothing outside the CLI uses `migrate::reflect`/`schema_cache`/`dump`. Self-profile puts type-check plus borrow-check of `migrate::{reflect, schema, tasks, runner}` at about 0.9 s of about 28 s, so expect about 1 s, not 2-3 s. |

### Coherence is not the cost (self-profile, loco-orm, app feature set, non-incremental)

`-Ztime-passes` reports `coherence_checking` 7.3-8.3 s. A self-profile with query keys (`-Zself-profile -Zself-profile-events=default,args,query-keys`, read with a 60-line script, no external tool) shows:

- All `coherent_trait` queries together: about 0.1 s (`Debug` 19 ms, `Clone` 12 ms, `Copy` 7 ms; the biggest of ours, `Nth`, `Operand`, `SetAt`, `Present`, are 1-2 ms each). `crate_inherent_impls_overlap_check`: 7 ms. The 6,000 impls and the generic `SqlType`/`Value`/`Operand` families are cheap.
- The 7.7 s that `-Ztime-passes` files under `coherence_checking` is `check_type_wf` (30,065 `check_well_formed` calls). Well-formedness of an `async fn` or `-> impl Trait` item needs `type_of_opaque` (1,201 of them, 6.6 s inclusive), which type-checks the body. That is the same typeck work that `type_check_crate` would otherwise do; it is attributed to the first query that asks for it.
- Removing the 63 `within_pos!`/`within_opt!` impls (a third of the `Within` impls) left the pass at 8.3 s against 7.3 s, i.e. no change.

### Where the front-end time actually is (self time, profiling overhead included)

| query | self | count |
|---|---|---|
| `typeck_root` | 4.9 s | 11,944 bodies |
| `mir_borrowck` | 3.9 s | 10,506 bodies |
| `codegen_module` | 2.1 s | 16 CGUs |
| `evaluate_obligation` + `type_op_prove_predicate` | 2.8 s | 316k + 116k |
| `check_well_formed` | 0.85 s | 30,065 |
| `layout_of` | 0.74 s | 411k |

Per-module type-check plus borrow-check is flat: the largest, `write::assoc`, is 0.6 s for 272 bodies (about 2 ms per body); the next ten modules are 0.2-0.4 s each. There is no module or impl family to outline or gate. loco-orm's front end is proportional to its body count (about 12k type-checked bodies, 2 ms each), and the only lever is generating or writing fewer bodies. That is a code-size reduction, not a build-structure change, and with a 1.5 s noise floor none of the remaining single cuts is measurable.
