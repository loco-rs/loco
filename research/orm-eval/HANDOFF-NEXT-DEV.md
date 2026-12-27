# loco-orm: handoff to the next developer (2026-12-13)

This file supersedes `NEXT-DEV-PROMPT.md` and the "Takeover" section of `HANDOFF.md`. Both described
older states (batch b160, verify 118, sea-query layering) that no longer apply.

## What this is

`loco-orm` is a port of Rails ActiveRecord to Rust, for Loco. The unit of measure is **Rails tests ported
and passing**. Owner rules that still hold:
- Sea-ORM and sea-query are gone (D142). sqlx is the only database driver, and only
  `loco-orm/src/driver/` may use it (`python3 scripts/orm/layers.py` checks this).
- Missing features are built, never excused (D205).
- Excluded by the owner (D61): implicit lazy loading, dynamic finders, an ambient connection, `dyn Any` in the public API, and column names as strings.

## Where it stands

| Measure | Value |
|---|---|
| Rails rows | 10,200 in the manifest: **9,494 of 9,494 applicable pass**, 706 do not apply (verify 146, base 67ebb1de9) |
| Speed vs raw sqlx (after batch 1) | SQLite find, list, insert, update, eager: 1.07-1.27, 0.89, 0.68, 0.91-1.04, 0.98-1.01. PG: 0.97-1.01, 0.92-0.99, 0.68-0.82, 0.79-0.80, 0.91-1.04 |
| Quality KPIs | `state/QUALITY-2026-12-12.md` (29 KPIs, thresholds and sources, why each miss happens) |
| Decisions | `state/DECISIONS.md` (about 1,450 rows; one file per decision in `state/decisions/`) |

**Batch 2** (`coord/PERF-BATCH2.md`, every remaining optimization in one go) is fully merged at
419b5d018. **Verify 147 checks it.** Its result is at the end of this file, or, if it is not there, the
run was cut off: re-run it (see "Running the checks").

## Repository map

| Path | What |
|---|---|
| `loco-orm/` | the ORM library. `driver/` (sqlx, pools), `render/` (SQL text), `query*`, `load.rs` (eager loading), `write*` (save, callbacks), `migrate/`, `exec*` (execution, transactions, instrumentation) |
| `loco-orm-macros/` | `#[model]` and friends (split into 14 modules in batch 2) |
| `loco-orm-conformance/` | the ported Rails tests. `manifest/` (one row per Rails test: port / na with a reason), `oracle/` (Rails traces recorded from real Rails, compared at run time), `tests/<area>/main.rs` |
| `loco-orm-corpus/` | small real apps written in loco-orm and in Rails, diffed |
| `loco-orm-bench/` | speed (`run.sh`), allocations (`--allocs`), concurrent and bulk (`--extra`), compile time |
| `scripts/orm/` | gates and `verify.sh` (protected: change only in its own commit with a decision) |
| `research/orm-eval/` | plan, KPIs, decisions, verify results, coordinator notes |

## Machine setup (a fresh container needs all of this)

1. `bash scripts/orm/bootstrap.sh`: toolchain 1.98, PostgreSQL 16 and the Rails oracle checkout.
2. PostgreSQL 18 with pg_hint_plan, for the 7 rows that need it:
   - Install from PGDG (`apt.postgresql.org`): postgresql-18 and postgresql-18-pg-hint-plan.
   - Cluster `18 main` on port 5433 with `shared_preload_libraries='pg_hint_plan'`.
   - Role orm/orm as superuser, database orm_test, `CREATE EXTENSION pg_hint_plan`.
   - Set `ORM_PG18_URL=postgres://orm:orm@localhost:5433/orm_test`. Without it, those 7 rows report a skip.
3. **Pin the client tools to PG 16:** link pg_dump, pg_restore, pg_dumpall and psql in `/usr/local/bin` to
   `/usr/lib/postgresql/16/bin/`. Otherwise pg_wrapper picks the 18 tools for TCP connections, and
   `pg_dump` 18 writes `SET transaction_timeout`, which the 16 server rejects. That broke 4 structure tests.
4. Optional, all used by the scripts when installed: `cargo install --locked cargo-nextest sccache cargo-mutants`.
5. `cargo update -p serde_json -p serde`. The root `Cargo.lock` is git-ignored, and old locks carry
   serde_json 1.0.154, which has 3 RustSec advisories.

## Running the checks

- Quick gates before any merge:
  ```bash
  python3 scripts/orm/manifest.py lint
  python3 scripts/orm/layers.py
  bash scripts/orm/banned.sh
  python3 scripts/orm/oracle_lint.py
  python3 scripts/orm/ui_probe_lint.py
  cargo fmt --check
  ```
- Full verify, which takes several hours. Use the next unused number N under `state/verify/`:
  ```bash
  RUSTUP_TOOLCHAIN=1.98 ORM_PG_URL=postgres://orm:orm@localhost/orm_test ORM_PG18_URL=postgres://orm:orm@localhost:5433/orm_test CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ORM_KEEP_GOING=1 bash scripts/orm/verify.sh N
  ```
- Targeted verify: `verify.sh unit --through V4 --only <bin>,<bin>`. Its output goes to `target/unit-verify`.
- Scoring: `python3 research/orm-eval/coord/kit/coordinator/real2.py <verify dir>`. It judges each row only on the
  databases Rails runs it on. A pass needs every run to be ok, with at least one real check.
- Bench: `loco-orm-bench/run.sh <dir>`, `target/release/loco-orm-bench --allocs` (feature `alloc-count`),
  and `--extra` for the concurrent and bulk runs.
- Mutation sample: `bash scripts/orm/mutants.sh <verify dir>`.

Practical constraints:
- **Never run two cargo jobs at once.** `scripts/orm/cargo.sh` serializes them with flock.
- **trybuild `.stderr` files are blessed only on rustc 1.98.**
- **Disk is tight.** Each worktree has its own target dir. Tests used to leak temp dirs (27 GB in /tmp);
  batch 2 fixed that in loco-orm/tests and in the conformance harness. Delete `src/**/*.snap.new` and
  root `*.profraw` after a run.
- **An idle cloud session is reclaimed and the container restarts, which kills a detached verify.** Run
  verify with nohup setsid, and keep a tracked background task that waits for it.

## Rules for changes

- Protected files change only in their own commit, with `state/decisions/D<n>.md` and a DECISIONS.md row:
  oracle traces, TRACES.sha256, `oracle/mappings.toml`, `manifest/reasons.toml`, `scripts/orm/*` and
  `state/api-index.txt`.
- Rails behaviour is the reference. Any change to rendered SQL must keep the oracle's SQL checks passing.
  Either keep the SQL identical, or add an equivalence entry in `manifest/sql-equivalences.d/` with a decision.
- Fix forward: no force-push and no rebase on shared branches.
- Any change to query rendering needs the conformance suite run on PostgreSQL before merge; `cargo check` is not enough.
- ui snapshots and fmt use `cargo +1.98`. Bless with `TRYBUILD=overwrite` on that toolchain only.
- Size target (F6): keep `loco-orm/src` + `loco-orm-macros/src` at or below 145,905 lines, net ≤0 per batch. The 116k target is not pursued: it conflicts with full Rails compatibility.
- F1 excludes the 7 PostgreSQL-18-only rows when no PG18 server is available (n/a, not failures).
- F7 (build time) is closed as not met: 8.71 s vs the 7.4 s target.

## How the work was run (if you keep the same model)

- **Integration branch:** `claude/zen-cerf-rrf4oa`.
- **Units:** each unit is a cloud session that owns a disjoint set of files, writes and compiles only, and pushes to
  `claude/orm-unit-<x>`. The coordinator merges with `coord/kit/coordinator/merge1.sh <x>`, which needs
  `ORM_MT=<merge worktree>`. It runs the gates and pushes. Then the coordinator runs one full verify per batch
  and sends each unit a fix list. The batch plans in `coord/PERF-BATCH*.md` show the format.
- **Unit sessions do not carry over to another account:** relaunch them, or work directly.

## Open items (ranked)

1. **Verify 147 result.** See below. Regressions go to the area's owner. The riskiest batch-2 changes are:
   - XC: the render/expr split, and Postgres `= ANY($1)` for IN lists of 100 or more binds (D3795);
   - XB: the migrate/dump splits;
   - XK: 574 test files merged into 25 `grp_*` binaries. A cross-test failure there means shared global
     state, so move that file back to a standalone binary;
   - XI: per-model compile-time SQL (D3798), checked once against the rendered SQL;
   - XL: nextest in verify.sh (D3763).
2. **Bench after batch 2:** run `run.sh` and `--extra`. Two things to watch:
   - SQLite find-by-key was 1.07-1.27× raw sqlx; the target is ≤1.10.
   - Concurrency: `Hooks::note_prepared` is still one global mutex per statement (exec.rs). Batch 2 made
     it cheap but kept it shared. If the 32/128-task runs lose to sqlx, make it per connection.
3. **Mutation score** (KPI 5) has never been measured. Run mutants.sh.
4. Not done in batch 2:
   - fewer allocations while building the query AST (XC);
   - a feature gate for `structure` (XD: it is called from migrate trait impls, so a cfg cascades);
   - 5 exhaustive matches still above complexity 15 in error.rs and msgpack. They are kept on purpose:
     splitting them would lose the compiler's check that every variant is handled.
5. **Unmaintained dependencies:** chrono, chrono-tz and unsafe-libyaml stay (D3781 explains why and when to revisit).
   unsafe-libyaml is now optional behind the `yaml` feature.
6. **loco_rs, outside the ORM:** 122 tests fail per database in every verify. They are Redis session store and
   OAuth snapshot tests, and need Redis or snapshot review.
7. **Stray directory:** `postgres:/orm:orm@localhost/` was committed by corpus commit d3a7462f8. A test used a URL as a
   path. It is removed in the commit that adds this file. If it comes back, fix the corpus test that writes it.

## Verify 147 (batch 2): result

Verify 147 (base 419b5d018) is in `state/verify/147-red/README.md`:
- Rails: 9,494/9,494 pass (sqlite, sqlite-rev, pg each 8,905 ok; guide 483 ok).
- loco-orm's own tests: red. PG 10 failures plus the kpi12 groups; SQLite 1 failure; about 400 tests missing; mutants.sh could not start (baseline failure).
- Bench: Postgres eager loading 32-42x slower than sqlx (D3795, `= ANY($1)` gets a generic plan).

## State at handover (branch `claude/zen-cerf-rrf4oa` at 581014ef7)

Every fix from the verify-147 list is merged, but no full run has checked them:
- XC 4d1684f1: D3795 reverted (D3796); PG IN lists are one bind per value again. Fixes the eager regression and `bind_limit_boundary_postgres`.
- XF: xf_statements updated to D3780 (writes prepared).
- XH: Error back to 104 bytes.
- XL: verify.sh uses nextest only for packages in `ORM_NEXTEST_PKGS` (default empty).
- XJ f175b0ea: compile_time.py bypasses sccache (the earlier 0.09 s figure was sccache).
- XK 5cde3200:
  - The kpi12 failures were scratch guards deleting the SQLite file under an open Db; fixed.
  - Cipher test now compares the whole message, as Rails does.
  - 42 static tokio Mutex serialisers became `scratch::Serial`, a cross-process file lock; kpi15 bounds are now 30 s.
  - The ~400 missing tests are grp_aw_correlate (115) and grp_in_m (323): they overflow the stack unless `RUST_MIN_STACK=268435456` (from `.cargo/config.toml [env]`) reaches the test process. Confirm it does in the next verify.

Verify 148 was started on 581014ef7 and stopped at V1 for the handover. No unit session has work in flight; all were told to push and stop. The hourly coordinator task is disabled.

## First thing to do

1. Run full verify 148 at `claude/zen-cerf-rrf4oa` (command in "Running and scoring checks"; set `ORM_PG18_URL`; needs more than 15 GB free).
2. Score it with `coord/kit/coordinator/real2.py`. Expect 9,494 Rails rows passing and loco-orm green with about 2,713 tests.
3. Run `scripts/orm/mutants.sh`, then the bench (`run.sh`, `--allocs`, `--extra`) and `compile_time.py`.
4. Fill in the bench and mutation rows of `state/QUALITY-2026-12-12.md`.
