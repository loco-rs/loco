# M18: real-app dev loop, saas starter (561625205)

App: `loco new --db sqlite --bg async --assets serverside` (the saas starter), `LOCO_DEV_MODE_PATH` = this checkout, toolchain 1.98,
`cargo build` (dev profile, incremental on), own target dir, 4 cores, nothing else running. One run per row unless stated;
cargo's `--timings` HTML gives the front end / codegen split (`UNIT_DATA` sections). No src changes anywhere.

## Times

| step | wall | where it goes |
|---|---|---|
| cold build (all deps + app) | **181 s** (second cold run with `debug=line-tables-only`: 205 s) | 565 CPU-s over 4 cores (141 s if perfectly packed): codegen 274, front end 147, rest build scripts / cc / proc-macros |
| no-op rebuild | 0.4 s | |
| edit one **model** field (`User`: add `Option<String>`) | **9.6 s** (9.4 s on a second field) | app lib 7.9 s (front end 6.8, codegen 1.1) + bin 1.3 s (link) |
| edit one **controller** (comment: 2.6 s, 2.5 s; real code change: 2.5 s) | **2.5 s** | app lib 1.4-1.7 s (front end ~1.0, codegen 0.6) + bin 0.7 s (link) |
| `cargo loco start` to first 200 on `/` (binary already built, sqlite, auto_migrate on, fresh db file) | **0.44 s** | no build step; run after the build above |

Link is not a problem: the bin unit is 0.7-1.8 s.

## Cold build, by crate (wall, front end / codegen)

| crate | s | front end / codegen |
|---|---|---|
| loco-orm | 48.9 | 25.6 / 23.3 |
| loco-rs | 42.0 | 23.2 / 18.7 |
| loco-orm-macros | 24.4 | proc-macro (syn full + extra-traits, regex) |
| syn x2 | 17-18 | |
| tera | 16.8 | 1.5 / 15.3 |
| libsqlite3-sys | 14.2 | cc build |
| rustls | 14.1 | |
| m18app (lib) | 12.2 | 9.0 / 3.2 |

Critical path: loco-orm-macros (starts 86.6 s, ends 111.0 s) -> loco-orm (111-160 s) -> loco-rs (ends 178.6 s) -> bin (180.4 s).
`loco-orm` and `loco-rs` are 91 s of the 181 s wall between them, and they serialise behind the proc-macro crate.

## Why a model edit costs 4x a controller edit

`rustc -Ztime-passes -Zmacro-stats` (with `RUSTC_BOOTSTRAP=1`, separate target dir) on the lib after the field edit, 9.2 s total:
`generate_crate_metadata` 5.0 s, `monomorphization_collector_graph_walk` 4.8 s (the two overlap), borrow check 1.6 s, type check 0.9 s, coherence 0.7 s,
codegen to LLVM IR 0.85 s, LLVM 0.8 s, macro expansion only 0.13 s.
So the macro runs fast; what hurts is what it expands to: `#[model]` on `User` expands to **2,465 lines** (114 KB), 11 `#[derive(Deserialize)]` add another 2,326 lines.
A controller edit leaves the model's query results valid; a model edit invalidates every query downstream of the generated impls.

## Top 3 fixes

1. **Don't compile loco-orm / loco-rs / tera / syn in a cold app at all** (shared prebuilt deps: sccache or a CI-cached target dir; `loco new` could ship a `.cargo/config.toml` hint).
   Expected: cold 181 s -> about 20-25 s (app lib 12 s + bin 2 s + check) on a warm cache; this is the whole cold cost bar the app itself. Not measured; the 12.2 + 1.8 s app units are.
2. **Shrink the `#[model]` expansion** (GEN's target of about 1,000 lines per model, now 2,465 for User): the model-edit step is 7.9 s lib of which about 6.8 s is front end driven by what the expansion generates.
   Expected: 2-3 s off a 9.6 s model edit if time follows expansion size (estimate; no measurement until GEN's cuts land, then re-run this table).
3. **Cut the loco-orm front end** (25.6 s of its 48.9 s, on the critical path behind the proc-macro): generic-heavy query builders instantiated in downstream crates also feed the `monomorphization_collector` cost above.
   Expected: unknown until profiled; each 10 s off loco-orm is 10 s off cold wall because it is on the critical path.

## Tried, no gain

`CARGO_PROFILE_DEV_DEBUG=line-tables-only` cold: 205 s vs 181 s (CPU sums: codegen 317 vs 274 s, front end 168 vs 147 s; the second run was simply slower, not faster). Not a fix.
Linker: bin unit under 2 s; a faster linker would save about 1 s.

## Caveats

One run per step; the cold runs differ by 24 s, so treat single-digit-second differences between cold runs as noise.
Incremental numbers are repeatable to under 0.2 s across the two edits of each kind.
The `-Z` flags were used on stable 1.98 via `RUSTC_BOOTSTRAP=1` for measurement only, in a throwaway target dir.
