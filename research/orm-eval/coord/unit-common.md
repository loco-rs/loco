You work in your own git worktree (cwd), branch cut from claude/zen-cerf-rrf4oa. Small commits; do not push; the coordinator merges. Commit trailers:
Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_01GMTETfbX3DV4sLLRahSWXw

Checks: follow research/orm-eval/state/UNIT-CHECKS.md exactly (read it first). rustfmt/clippy are NOT required: spend no tokens on lint cleanups. Before handing back, `scripts/orm/verify.sh unit --through V4` must be green with KPI 4 at "0 of N still pass"; quote both lines in your report.

Hard rules: sea-query only under loco-orm/src/render/, sqlx only under loco-orm/src/driver/ (scripts/orm/layers.py; rank any new module there); no sea-orm; no string column names, dyn Any, ambient connection, implicit lazy loading, dynamic finders (owner-excluded). Typed, Rust-safe, ActiveRecord/Laravel-like ergonomics. No backwards compatibility. Rulings to follow: DECISIONS.md D61, D66, D87, D93, D94.
Shared files: DECISIONS.md and GAPS-PP.md append-only (write via a temp file, never truncate). New loco-orm features: SQL snapshot + behaviour tests on both dialects (pattern loco-orm/tests/q5_features.rs), a SPEC.md line, a guide example (loco-orm/docs guide; grep how q5 added section 39 and pick the next free number; if it collides at merge the coordinator renumbers).
Rails source: /home/user/orm-ext/rails-8.1.4.1/activerecord (test/cases, test/models, test/fixtures, test/schema, lib/).
Be economical with tokens: grep, read only what you need, run filtered tests while working. Stop after a complete batch rather than half of one.
Report <=150 words: what was built, rows ported per Rails file, unit-verify summary + KPI 4 line, gaps recorded, rulings you made (you decide API questions yourself per D93; list them in your D-entry, do not ask the owner).

## Conformance crate layout (D268)

The conformance library used to be one crate of ~1,480 `#[model]` structs and OOMed rustc (>13.6 GB). It is now a chain of crates under `loco-orm-conformance/crates/`: `core` -> `ar1` -> `ar2` -> `ar3` -> `ar4`, and `loco-orm-conformance` is a facade (`pub use loco_orm_conformance_ar4::*;`). Every source file stays under `loco-orm-conformance/src/**`; the crates are thin `lib.rs` / `ar_mods.rs` / `assoc_mods.rs` files using `#[path]`. Public paths (`loco_orm_conformance::ar::x::Y`) do not change.

Registering a new unit module (do NOT add `pub mod x;` to `src/ar.rs`):
- `src/ar/<x>.rs`: add `#[path = "../../../src/ar/<x>.rs"] pub mod <x>;` to `crates/arN/src/ar_mods.rs`.
- `src/ar/assoc/<x>.rs`: same line (path `.../src/ar/assoc/<x>.rs`) in `crates/arN/src/assoc_mods.rs`.
- Pick the LOWEST layer (core < ar1 < ... < ar4) in which every module you reference already exists. Prefer the lightest crate (keep each at ~350 models or fewer; peak RSS stays under 4.5 GB). Add a new `arN` (copy ar4) when ar4 gets heavy.

Rules that the split forces:
- A module can only reference modules in its own crate or lower layers.
- Inherent impls (`impl Comment { .. }`) and `#[morph_to]` targets must live in the crate that defines the type. If a morph target is in another crate, use `#[morph_to(.., no_from)]` plus a manual `impl From<Id<T>> for Enum`; otherwise put both in the same layer.
- `Ser` impls for `loco_orm` types (orphan rule) go in `src/ser_foreign.rs` (core only).
- Anything used from a higher layer must be `pub`, not `pub(crate)`; `macro_rules!` defined in a unit file is not shareable across crates (`#[macro_export]` ones such as `ser_model!` are fine).
- `oracle::root()` resolves to `loco-orm-conformance/` (the manifest is now two levels deeper, `crates/<x>`); never use `env!("CARGO_MANIFEST_DIR")` directly, use `oracle::root()` / `mig::migrations_root()`.
- Build with `scripts/orm/cargo.sh` and `CARGO_BUILD_JOBS` <= 2.
