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
- Status 2026-12-05: merged C1, A2, R1, Q2, K1, Y1. Verify 34 = commit 437ef87 (H1 I1 W1 D1 C1), run detached from worktree /home/user/verify-wt because cargo.sh's machine-wide lock queues it behind unit verifies; then copy `state/verify/34` into the main tree and record (record.sh steps by hand). Verify 35 covers A2 R1 Q2 K1 Y1. Open: J1, T2 (local worktrees), S2, W2 (cloud, sent back with rulings), N2 (cloud). Merge helpers: a function-level 3-way merge of test files avoids losing ports when two units touch one test file.
- [x] Bootstrap; `scripts/orm/verify.sh unit --through V4` with `ORM_PG_URL=postgres://orm:orm@localhost/orm_test`; fix breakage from the H1/I1/W1/D1 merges.
- [ ] `ORM_TRAILER="<your trailer>" scripts/orm/record.sh 34 "H1 I1 W1 D1"` (background, long timeout) → verify 34 green.
- [ ] `git apply state/pending/j1-join-model-unverified.patch`, finish it (PG + perturbation), add D112 row + manifest/GAPS rows, merge, delete the patch.
- [ ] Batch 5 (D117) launched 2026-12-05: local worktree units J1 (finishes the parked patch), A2 autosave, C1 collection ops, T2 STI; cloud sessions R1 Q2 S2 K1 W2 Y1 push to `claude/orm-unit-<x>` (ids in STATE.json `units`). Merge cloud units with `git fetch origin claude/orm-unit-<x> && git merge --no-edit FETCH_HEAD`, same checks as step 3 of the loop. Check them with `list_sessions children` / `get_session`.
- [x] After A2 merges: unit N2 nested attributes (cloud, launched), then relations_test unscope rows, has_one-through leftovers.
- [ ] Units, biggest first (remaining after batch 5): autosave, collection-proxy, nested-attributes, STI, relation merge, belongs_to/has_one-through writers, relations_test unscope rows, query-cache, schema-reflection.
- [ ] Verify after every 3–4 merged units; update the status page after each verify.
- [ ] Late stage only: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`.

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
