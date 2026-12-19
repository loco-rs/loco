# ORM build process review (2026-12-10 16:00 UTC)

Scope: the coordinator → units → verify → push loop of the loco-orm build on `claude/zen-cerf-rrf4oa`.
Everything below was measured from git, `state/verify/*`, the scratchpad verify logs, `orm_test` and the
unit branches as of 15:55. Nothing in the repo was modified (verify 124 is running). All proposed changes
are patches in `/tmp/claude-0/s/765457742273/scratchpad/process/`.

## 1. Measurements

**Landing rate.** The last full green verify is **104 (2026-12-09 11:33)**: 28 h ago. Of the 14 numbered
runs since then with a known outcome (105-107, 115, 116, 117/118 stopped, 119-123), **0 were green**.
For comparison, 82-104 went green 21 times in about 18 h, one every 45-60 min, and each green pushed a batch.

| | value |
|---|---|
| Last push of the base | eb4004d06, 06:48 (a handoff push, not a green) |
| Local commits waiting to be pushed | 158 (06:47 → 15:54, 9 h) |
| Wave-3 unit work waiting (10 branches) | 191 commits, 810 file changes; **0 merged** since launch (14:06) |
| Queue items claimed since 14:30 / decision numbers spent | 60 / D1843-D1902 (≈40 an hour) |
| Coordinator commits that are only claims (14:28-15:55) | 64 of 69 |
| Fixes already in the unpushed base that units rediscover on eb4004d06 | render ddl golden + select pins (9b4801528, D2066), s_ddl_populated (1b50f3c37), in_adapter_batch (D1831.6): **all unpushed** |

**Verify durations** (from file mtimes; V2 is skipped without --strict):

| run | V0 | V1 check | V3 build | V3 tests | total | result |
|---|---|---|---|---|---|---|
| 119 (cold) | 1 m | 10.5 m | 22 m | 25 m | 58 m | red V3 (4 merge regressions, D1829) |
| 120 | 0 m | 9 m | 11 m | 18 m | 38 m | red V3 (6 compile-fail probes compiled, 1 PG; D1830) |
| 121 | 0 m | 10 m | 12 m | 18 m | 40 m | red V3 (8 items + PG down + AR gems gone; D1831) |
| 122 | | | | | ≈60 m | red V3 (st_array_mutate leftover broke d1030_pg_text_types) |
| 123 (warm) | 0 m | 0.1 m | 0 m | **28 m** | 28 m | red V3 (kpi12_apps commerce/cms PG id races) |

- In 123 the conformance runs finished at 16 min. The critical path was the loco-orm job:
  `kpi12_apps` took **1277 s of its 1482 s**, because it runs the 10 apps one at a time behind a mutex.
- **V4 (PG conformance) has not run since v104.** Every red since then stopped in V3, so the Postgres
  numbers on the status page are 28 h old.
- Between 121 (10:10) and 122 (≈14:25), 4 h went to a manual full `cargo test` and fixes (D1831), with no
  verify running.

**Red causes, v105-v123** (one red often has several causes):

| class | runs | examples |
|---|---|---|
| semantic merge drift (stale ui stderr, pinned snapshots, union-merged doctest fences, probes that now compile) | 106, 107, 116, 119, 120 | D1829.3-4, D1830.1, D2066 pins |
| nondeterminism / races | 107, 116, 121, 123 | preload instance order, be_pg_warnings stream, kpi15 cancel, corpus PG ids |
| shared PG database state | 116, 122 | be_fault_telemetry PG reuse, st_array_mutate hstore[] |
| environment after a container restart | 121 | PG stopped, AR gems missing |
| lint | 115 | fmt, oracle_lint |

**State of the shared database.** `orm_test` (read with the new `pg_leftovers.sh`) holds **169 leftover
schemas, 589 tables (118 in public), 385 sequences and 3 extensions (citext, hstore, ltree)**, 42 MB. At least
four tests create extensions and never drop them: cw_pg_partials, d971_pg_kinds, ea_pg_partial_rows and
qr_pg_rename_table. V4 already isolates each binary (pg_isolate.sh, D1421/D1814), but **V3 runs the
loco-orm PG tests and kpi12_apps against the shared `orm_test`**. So every run inherits all earlier
runs' state.

**Merge forecast** (`kit/train_check.sh`, a read-only `git merge-tree` of each tip):

- 4 of 10 tips conflict with the base already: xb d972_ignore_case.rs; xc error.rs + corpus_diff.py;
  xd catalog.rs, migrations.md, ar_change_table.rs, corpus_diff.py; xf corpus_diff.py.
- 31 unit pairs conflict with each other. The conflicts sit almost entirely in three append hotspots:
  `docs/guide/querying.md` (10/10 units), `loco-orm-corpus/Cargo.toml` (one `[[bin]]` per new app),
  and `corpus_diff.py` (6 units).
- DECISIONS/SPEC/GAPS-PP do not conflict: `.gitattributes merge=union` handles them.
- Two semantic hazards that a textual merge will not show:
  1. **XH rewrote querying.md** (−1232 lines) while every other unit appends to its end.
  2. **Three incompatible `EXPECTED_DIFF` mechanisms** were invented independently in corpus_diff.py:
     xc/xf (XDIFF/XPASS), xd (per-app steps/tables) and xe (schema filter). The coordinator's own
     e91cbe0a9 makes a fourth edit to the same file.

## 2. Bottlenecks, ranked by velocity impact

1. **The push gate is a full, all-or-nothing verify that has not passed in 28 h.** Each red costs a
   30-60 min rerun plus fix time; 119→123 is 5 reds in 9 h. Units cannot merge fixes that already exist
   (symptom 3), so they rediscover them, and their branches drift (symptom 2). Owner ruling **D452
   (2026-12-09) already removed this gate.** It says: push after a merge batch whose items have unit
   GREENs, plus the coordinator's cargo check and manifest lint; the full verify runs every ~3 h as the
   record and is fixed forward. The wave-3 instructions ("after verify 122 ... base pushed") went back
   to the pre-D452 rule. D452 is mentioned only in one HANDOFF log line, so the takeover probably lost it.
2. **Shared-state and environment reds**: 3 of 9 recent reds, and they recur by construction. V3 uses
   the polluted shared `orm_test`. A container restart drops PG, the AR gems and psycopg, and that is
   found an hour into V3 (121) instead of in the first second.
3. **Serial coordinator in the claim path.** 64 of 69 coordinator commits since 14:28 are queue claims.
   Every unit "done" costs a coordinator turn, a QUEUE.md edit and a `next_decision` bump. Meanwhile
   **no unit work has been reviewed or merged**, so the inventory grows by about 40 items an hour,
   which is faster than it can be merged. Throughput is set by landing, not by claiming.
4. **Big-bang merge waves.** Merging 10 branches × ~19 commits at once into a base that moved 158
   commits produces exactly the semantic drift that turned 119/120 red: ui stderr help lists,
   compile-fail probes that now compile, pins.
5. **V3 critical path is one serial test** (kpi12_apps, 21 min of a 28 min warm verify).

## 3. What I changed (as patches; nothing in the repo modified)

All patches are in `/tmp/claude-0/s/765457742273/scratchpad/process/`. Each passes `git apply --check`
against HEAD e91cbe0a9.

| patch | protected? | what / why |
|---|---|---|
| `P1-verify-fresh-pg-db.patch` | **yes** (scripts/orm/verify.sh) | A run that reaches V3 creates `orm_verify_<N>_<pid>`, points ORM_PG_URL at it, and drops it on exit (also for `verify.sh unit`). It starts a stopped cluster up front and fails in second 1 instead of minute 40. `ORM_VERIFY_SHARED_DB=1` restores the old behaviour. **Rationale:** same remedy as precheck.sh's orm_precheck (D391) and V4's pg_isolate (D1421); it makes the st_array_mutate class (122, 116) impossible across runs without editing dozens of tests. Create/derive/drop tested against the local server; `bash -n` ok. |
| `P2-bootstrap-ar-gems-psycopg.patch` | **yes** (scripts/orm/bootstrap.sh) | Installs activerecord 8.1.4.1, sqlite3 and `psycopg[binary]` when missing, then prints ok/FAIL for PG, the Ruby AR stack and psycopg. **Rationale:** these are what a restart dropped in 121 (kpi12 "ar: None"), and the QUEUE "coordinator-only" item asks for it. Units run bootstrap first, so they stop rediscovering it. |
| `P3-kpi12-apps-two-at-a-time.patch` | no (test), sent as a patch per your request | Builds stay serialized (one target dir), but the diffs run `KPI12_APPS_JOBS` at a time (default 2; 1 = old order). corpus_diff already uses mkdtemp workdirs and pid-named PG databases. Typechecked with rustc 1.98 standalone. Expected: kpi12_apps 21 → ~11 min, so a warm V3 drops from 28 to ~17 min (conformance-bound). Watch the racy steps under load; set 1 if they flake. |
| `P4-gitattributes-corpus-cargo-union.patch` | no | `loco-orm-corpus/Cargo.toml merge=union`. Removes 13 of the 31 pairwise conflicts; a duplicated bin name fails V1 loudly. |
| `P5-kit-train-check-pg-leftovers.patch` | no (coord/kit) | `kit/train_check.sh` (read-only merge forecast: conflicts per tip, per pair, hot files) and `kit/pg_leftovers.sh` (what a database holds besides defaults). `chmod +x` after applying. |

Not patched, on purpose:
- **corpus_diff.py:** you are editing it (e91cbe0a9) and three units carry competing mechanisms. See R5.
- **Per-test DROP EXTENSION clean-ups:** dropping an extension while another test in the same binary uses
  it creates a new race. P1 fixes the cross-run class for every test at once.

## 4. Recommended operating procedure

| # | change | needs | expected gain |
|---|---|---|---|
| **R1** | **Re-apply D452 now.** Push the base after (a) each merged item has a unit targeted GREEN, (b) your post-merge checks pass: no markers, no duplicate D rows, manifest lint, `cargo check --all-targets` on the 8 crates, plus `verify.sh unit --only <bins the batch touched>`. The full verify runs every ~3 h as the record and is fixed forward (no rebase, no force-push). Push the current 158 commits once 124's V3 shows no new class of red. | coordinator (owner ruling already exists; confirm it still stands) | Units unblock today. Base staleness drops from 9 h to under 1 h. Rediscovered failures go away. |
| **R2** | **Apply P1 + P2 first, then P3.** | coordinator (P1/P2 protected: own commit + D row) | Removes the environment and shared-DB classes (~1/3 of recent reds) and ~10 min per verify. Each avoided red is ~45 min. |
| **R3** | **Units self-claim; number blocks per unit.** Give each unit 20 decision numbers (D1910-D1929 XA, D1930-D1949 XB, …; precedent: UNITS.md "Number blocks", D466). A unit claims the top unclaimed QUEUE item *in its own branch* (QUEUE.md line + D file), not via you; you settle collisions at merge (first merged wins). | coordinator | Removes ~64 coordinator commits per 90 min and the per-report round trip. Your time goes to reviews and merges, which are the actual constraint. |
| **R4** | **Merge train, small and continuous.** One unit tip at a time with `kit/mergeone.sh`, in the order `train_check.sh` suggests (clean tips first; **XH's querying.md rewrite first**, then everyone merges the base). Target: every GREEN merged within 30 min. Push after each 2-3 merges under R1. A unit must merge the pushed base before its next GREEN. | coordinator | Conflicts stay one unit's size. Semantic drift (119/120's reds) shows up per merge, not ten at a time. |
| **R5** | **One EXPECTED_DIFF mechanism before merging xc/xd/xe/xf.** Adopt xc/xf's XDIFF/XPASS design (an expected diff does not fail; a step that starts matching fails, so the entry is removed) with a decision number per entry. Move per-app masks into `apps/<app>/diff.json` loaded by corpus_diff.py, so new apps never touch the script. Broadcast it. | coordinator ruling | Removes a 6-unit hotspot and a 4-way semantic conflict. |
| **R6** | **Red-rerun policy without skipping tests.** On a red, fix forward and rerun only the failed binaries (`verify.sh unit --only <failed bins>`) as the push gate. The next scheduled full verify confirms. A test that fails then passes alone (123's races) goes into `coord/FLAKES.md` with an owner and a D number, stays in the suite and keeps failing runs. Its fix outranks new queue items, and a second occurrence blocks the push. No `#[ignore]`, no skip lists. | owner (amends D452's gate wording) | A red costs ~10 min instead of a 30-60 min full rerun. |
| R7 | **Staging branch.** Push every post-merge-checked batch to `claude/zen-cerf-rrf4oa-staging` (owner approved a `-wip` backup branch 2026-12-08 07:47; it was never used). Units merge staging. The main branch follows only full greens. Use this **instead of R1** if you want the "push only after full verify" rule kept for the main branch. | owner/coordinator | Most of R1's unblock without changing the main branch's gate. |
| R8 | **Use idle unit machines for verify shards** (D133 `--shard i/2` + `verify_merge.sh`, built, never used in wave 3). Only worth it once R1-R4 are in, because units are not idle then. | coordinator | V3+V4 wall time about halved; your machine stays free for merges and reviews. |
| R9 | DECISIONS.md (481 KB, 907 rows) generated from `decisions/D*.md` front-matter instead of hand-appended rows. Needs a ratchet.py change (protected). | owner | Removes the last shared append file; low urgency while union merge works. |

**First three to do:** R1 (or R7), R2, R3. Together they turn the base from "stale 9 h, red 28 h" back into
the Dec 9 cadence of a push every ~45-60 min, and they free the coordinator from about 40 claim turns an hour.
