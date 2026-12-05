# ORM build — handoff

You are the coordinator of the Loco ORM build. Run `/orm-resume` and follow this file.

## Goals (unchanged; owner-set)
- Build Loco's own ORM (`loco-orm`, `loco-orm-macros`) to the targets in `KPIS.md`, plan in `PLAN.md`.
- Layering: sea-query only in `loco-orm/src/render/`; sqlx only in `driver/`. No sea-orm, no migration crate (`python3 scripts/orm/layers.py`).
- ActiveRecord/Laravel-like **typed** API. No backwards compatibility.
- Owner-excluded only (D61): implicit lazy loading, dynamic finders, ambient connection, `dyn Any`, string column names. Everything else in Rails AR gets built.
- Decide yourself (D93). Clippy/fmt deferred to the end (D94). ≥70% of output tokens on Sonnet subagents (D80). Do not use the Workflow tool.
- Never publish crates, never open PRs/issues unless the owner asks. Loco 2.0 plan stays paused.

## Where things are
| What | Where |
|---|---|
| Decisions (table rows are what the ratchet reads) | `state/DECISIONS.md` |
| Run state, last green verify, probes | `state/STATE.json` |
| Gaps vs Rails | `state/GAPS-PP.md` |
| Conformance manifest (one row per Rails test) | `loco-orm-conformance/manifest/ar/**` |
| Ported tests / unit models | `loco-orm-conformance/tests/**`, `loco-orm-conformance/src/ar/assoc/<unit>.rs` |
| User guide | `loco-orm/docs/guide/querying.md` (next section: 51) |
| Unit brief template + common rules | `coord/unit-common.md`, `coord/batch-common.md`, examples `coord/unit-*.md` |
| Merge conflict resolver | `coord/merge_resolve.py` |
| Status page source | `coord/orm-status.html` (owner artifact: https://claude.ai/artifact/6Eo6Up24tZQacsovpjgmyx — republish as your own artifact; owner shares it) |
| Rails oracle | `$ORM_EXT/rails-8.1.4.1` (default `/home/user/orm-ext`, cloned by bootstrap) |

## State at handoff
- **Verify 33 green.** KPI1 SQLite 146/158, PG 153/162. KPI2 SQLite 787/2306 (34.1%), PG 804/2342 (34.3%). KPI3 4.2%. KPI4 0/1356. KPI5 137/137. Ratchet ok.
- Merged after verify 33, **not yet verified together**: H1 habtm (32 rows), I1 inverse_of (D110), W1 association writers `record.assoc(Rel)` (D111), D1 default scope / `unscoped` / `unscope` (D109).
- **J1 join_model parked**: `state/pending/j1-join-model-unverified.patch` (57 tests, 50 passed on SQLite before last fixes; PG never run; no D112/GAPS/manifest rows yet).
- Deferred buckets by size: autosave 202, collection-proxy 140, nested-attributes 116, schema-reflection 109, query-cache 95, STI 89.

## Next actions
- Status 2026-12-05 15:30: verify 35 GREEN at 1d311ab (A2 R1 Q2 K1 Y1 J1 T2 W2 + H1 I1 W1 D1 C1): KPI 2 1223/2786 sqlite, 1238/2822 pg (43.9%); KPI 4 0 of 1904. Verify 34 failed (harness hang, fixed by D132). Status artifact: https://claude.ai/artifact/QZUpbosLoFdNLrWmRnLazw (slug in STATE.json) — republish after each verify. Next free decision: D145 (D139 recorder, D140 W6-A, D141-D142 sea-query removed, D143-D144 driver: SQLite to rusqlite, Postgres stays sqlx; spike agent was stopped by the owner, not rerun).
- Owner approved process changes D133-D138 (verify sharding + per-test timeout, code-owned units with own guide page and decision file, Opus architect + Opus reviewer per unit (coord/review.md), benchmark KPI, early W6, cargo fmt now + periodic clippy).
- [ ] In flight (local worktree agents): D133 verify sharding/timeout (Sonnet), D136 loco-orm-bench (Sonnet), API audit 1 + W6 plan (Opus: coord/api-audit-1.md, coord/w6-plan.md). Review and merge each.
- [ ] Cloud units batch 5/6 told to re-merge base >= 1d311ab and re-verify: S2 N2 T3 A3 C2 X1 L1 Z1. For each green one: Opus review (coord/review.md) -> fixes -> merge (fn3way.py for shared test files, merge_resolve.py for docs) -> mcheck.sh -> commit.
- [ ] Batch boundary (after batch 6 merges): cargo fmt the ORM crates (D138); split docs/guide/querying.md into per-topic pages and move long DECISIONS sections into state/decisions/ (D134); renumber guide sections.
- [ ] Batch 7: Opus architect writes signatures per cluster (API-audit fix groups, W6 units, remaining association areas); ~6 code-owned Sonnet units; full verify as cloud shards (D133); clippy pass every ~5 verifies.
- [ ] Perf unit P2 (batch 7, driver owner): bench KPI 17 merged (loco-orm-bench, D136). SQLite: loco-orm ~90us find-by-key vs Diesel 1.6us (sqlx's worker-thread hop) and sqlx 60us. Hot spots: per-row Arc<RowInner> (driver/sqlite.rs:87), SQL re-rendered per call (add rendered-SQL cache), no `synchronous`/pragma config (sqlite.rs:20). Re-run the bench on an idle cloud machine first and set targets.
- [x] (D139) Fix Rails recorder: reset integer-id sequences before each test, re-record Postgres, drop pg-recorded-serial known_gaps.

## The loop
1. **Pick** a deferred bucket (`python3 scripts/orm/manifest.py` / `kpi.py` show counts). Write `coord/unit-<x>.md` (scope, Rails test files, manifest rows, API sketch, decision number to claim). Concatenate with `batch-common.md` + `unit-common.md`.
2. **Launch** 2–4 units in parallel: Agent `general-purpose`, `model: sonnet`, `isolation: worktree`, background. Each claims distinct D-numbers and guide-section numbers.
3. **Merge** each finished unit: `git merge --no-edit worktree-agent-<id>`; on conflict `python3 research/orm-eval/coord/merge_resolve.py <next-guide-section>` (keeps both sides in ar.rs, DECISIONS.md, GAPS-PP.md; check for duplicate `## N.` guide sections; hand-union `lib.rs` prelude). Then:
   `python3 scripts/orm/layers.py && python3 scripts/orm/oracle_lint.py && python3 scripts/orm/manifest.py lint && python3 scripts/orm/ratchet.py check && cargo check -q -p loco-orm-conformance -p loco-orm --tests`
   Commit, push, `git worktree remove -f -f <path>`, `git branch -D worktree-agent-<id>`. A unit that is not green → park as `state/pending/<unit>.patch`, never merge red.
4. **Verify** (step above), then refresh status page and STATE.json.

## Ratchet rules (they bite)
- Editing any `scripts/orm/*.py|sh|rb` needs a new DECISIONS **table row** naming the file.
- A manifest row moving to `na` from port/deferred/compile-fail needs `decision = "D<n>"` **and** a `| D<n> |` table row (a `## D<n>` heading alone does not count).
- Next free decision number: **D124** (D112, D114-D123 claimed by batch 5).

## Branching
Start from `claude/zen-cerf-rrf4oa`. Your session develops on its own `claude/...` branch; merge `claude/zen-cerf-rrf4oa` in at start if it moved. Commit + push before every stop.
