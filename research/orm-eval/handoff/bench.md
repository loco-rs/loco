# BENCH unit handoff

Branch `claude/orm-unit-bench` (merge, never rebase/force). Last bench commits:
`4e2d182db` fault-crate port to `.on(db)` terminals (see below), `b73400b8c` merge of integration `11023395a`,
`587155cd0` direct SQLite column in the release table, `db544c699`/`8979b07bf`/`dfb20df6b` release-bench.sh,
`27f42a64f`/`4de36273c` e9 overhead harness + bench binaries on the no-db API.
Integration at last contact: `38063501a6` (06a5160e6, executor erasure, accepted: find within +1%, llvm-lines -6.2% on the e9_overhead proxy).
My branch still carries macros commits (`0140a3c51`, `4983cf5b0`, `76686a0c5`, F6 cleanups) that CONFLICT with integration's gen_module/gen_parts/gen_relations refactor (dd8dbef8ca). Resolve or re-do them there; do not force.

## Release benchmark (`research/orm-eval/release-bench.sh [PASSES=3]`)
Builds loco `bench` + sqlx-raw `bench`, `bench_pg`, `bench_extra`, `bench_direct`; runs SQLite and PG b1-b5, c1-c12; python median table to `$OUT/table.md`.
Env: `OUT`, `CARGO_TARGET_BASE`. Start Postgres first (`service postgresql start`; user/pw/db `orm`; URL `postgres://orm:orm@localhost/<db>`); it creates/drops `orm_release_bench`. ~9 min per pass. Columns: loco us | raw sqlx us | loco/raw sqlx | direct C-API us | loco/direct (b1-b5 SQLite only). Raw sqlx runs `BENCH_RAW_TUNED=1`, pool 32, `BENCH_POOL_CHECK=off`. Run on the release SHA, 3 passes, taskset -c 0.
Smoke (1 pass, pushed tree): SQLite loco/direct b1 1.21x, b2 0.96, b3 1.13, b4 1.22, b5 0.98 (target <=1.5x). PG slow cells: c7 delete_all 2.00x, c8 count 1.54x, c1 1.36x, c12 3.20x (without the fix below).
e9 overhead harness: `research/orm-eval/results/e9/run.sh` + `e9_overhead` bin (callgrind Ir/op = (Ir@25-Ir@5)/20; parallel runs share /tmp scratch, run sequentially).

## Uncommitted work in /home/user/loco (container-local; patch copies below, may be lost)
Never committed: owner approval was not given.
1. c12 fix (PG eager_load has_many under limit, 972us vs raw 303us, 3.2x). Cause: per-row Rust work in joined-row assembly. Changes:
   - `loco-orm/src/query.rs` `group_parents`: read the single pk column from the row (`row.get_key`) and look it up (`rposition`) instead of decoding the full parent on every joined row; decode only the first row of each parent; fall back for composite/no pk.
   - `loco-orm/src/driver/postgres.rs` `get_key`: fast path for binary INT8 (`i64::from_be_bytes`).
   - `loco-orm/src/load.rs` joined has_many loader: build `target_rows` only when nested eager columns exist; move targets (zip `flat.into_iter()` with values) instead of `clone()`; `joined_present` iterates columns once with no Vec allocation.
   - raw `research/orm-eval/sqlx-raw/src/bin/bench_extra.rs` c12 line.
   Patch copies: `/var/tmp/c12-fix.patch`, `/home/user/orm-bench-work/c12.patch`. perf-pg owns c12; re-derive from the description if the copies are gone.
2. `loco-orm/src/migrate/reflect.rs`: `pg_index` returns `Option<DbIndex>` and skips an index whose definition is NULL (dropped mid-statement), using `get_array_opt_string`; caller uses `filter_map(... .transpose())`. Unrelated to c12. No saved copy beyond the working tree.

## F7 (real app) — not done
F7 apps (`research/orm-eval/results/F7/apps/c2`, `setup.sh`, `f7.sh`) and `examples/orm_blog` do not compile on integration (E0061: old `find(id, &ctx.db)` terminals after e9). Fix them (assigned as e31), then: F7 = add-column incremental rebuild (`f7.sh`, 5 interleaved pairs, medians) + llvm-lines (`cargo llvm-lines --lib`, `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0`) + clean build time. Proxy measured for 06a5160e6: `research/orm-eval/loco-orm` e9_overhead bin, dev, llvm-lines 93,857 -> 88,022.

## Fault-crate port (`loco-orm-corpus/maturity/fault`)
Done on my branch as `4e2d182db` (cherry-picks cleanly onto integration `dd8dbef8ca`): 76 E0061 errors, all old db-argument terminals -> `.run().on(db)` etc., via `loco-orm/tools/codemod/fix_from_diagnostics.py <diag.json> --base HEAD` run from the repo root (feed `cargo build --message-format=json`, repeat until 0 edits), then `cargo fmt -p loco-orm-fault`. Proof: `fault --self-test` exit 0; `fault --round 1 --dialect sqlite|postgres --seed 00000000deadbeef --out DIR --round-toml loco-orm-corpus/maturity/round.toml --pg-url postgres://orm:orm@localhost/postgres --budget-seconds 90` (run from `loco-orm-corpus/maturity`): sqlite 681 cases 0 failed, pg 179 cases 0 failed (exit 1 = budget truncation). Not run: full budget, clippy, layers, banned. Anyone re-porting should cherry-pick `4e2d182db` rather than redo it.

## Not run on recent pushes
clippy -D warnings, layers, banned checks on 27f42a64f..4e2d182db; conformance ui test passed on 27f42a64f only (~345 s).
