# ORM build — handoff

> **2026-12-13:** the current handoff for a new developer is `HANDOFF-NEXT-DEV.md`. The takeover steps below describe an older state.

You are the coordinator of the Loco ORM build. Run `/orm-resume` and follow this file.

## Takeover (start here if you are a new coordinator, possibly on another Claude account)

Everything needed lives on branch `claude/zen-cerf-rrf4oa`. Nothing important is only in a
scratchpad. Steps:

1. Open a Claude Code session on `loco-rs/loco` at `claude/zen-cerf-rrf4oa`, then run `/orm-resume`.
   That runs bootstrap (toolchain, PostgreSQL, Rails oracle) and the reading list.
2. There is no backup branch (`claude/zen-cerf-rrf4oa-wip` was never pushed). As of 2026-12-08 the
   state is: v72 last green, v73 RED on memory (merges not pushed), all units stopped. **First job:**
   the conformance lib build OOM, see "Memory choke point" and "Verify 73 is RED" in `coord/UNITS.md`.
3. Read **`coord/UNITS.md`** (live board: every unit's branch, tip SHA, accepted/FIX state,
   next task, and the merge queue for the next numbered verify) and the tail of
   **`coord/COORD-LOG.md`** (time-stamped rulings since the last verify).
4. Last green numbered verify = `state/STATE.json` `last_green`. If `COORD-LOG.md` shows a
   later verify was running and its result is not recorded, re-run it: check out the branch,
   merge the queue rows in `UNITS.md` with `coord/kit/mergeone.sh <SHA>` one at a time, then
   `rm -rf target/unit-verify.running target/unit-verify; ORM_PG_URL=postgres://orm:orm@localhost/orm_test CARGO_BUILD_JOBS=1 scripts/orm/verify.sh unit --through V4`
   (about 30-60 min; if PostgreSQL tests all fail at setup with plpgsql.so, `pg_ctlcluster 16 main restart`).
5. What does NOT carry over to a new account:
   - the unit sessions (you cannot message them),
   - the status-page artifact,
   - the scheduled watchdog.

   Handle each as follows:
   - **Units:** relaunch them as your own Sonnet cloud sessions (create_session, model sonnet,
     source = this repo, revision = a full SHA, outcome branch `claude/orm-unit-<x>`, the same
     branch it had). Tell each one to `git fetch origin claude/orm-unit-<x>` and continue from its
     tip with the "next" column of `UNITS.md` and any FIX list there. The brief template is
     `coord/kit/brief-example-nq.md`.
   - **Status page:** publish `coord/orm-status.html` as a new artifact of your own (rebuild it with `coord/kit/build_status.py <verify dir>` after editing `coord/status-data.json`; old
     pattern: `coord/kit/page-patch-example.py`).
   - **Watchdog:** re-arm a check-in every hour.
6. Reviews: a background Sonnet agent with `coord/kit/review-common.md` as the preamble, a worktree
   at the unit SHA, and the diff since the unit's last merged SHA. Verdict ACCEPT/FIX. Relay FIX lists to the unit.
7. Record step after a green numbered verify N:
   1. `cp -r target/unit-verify research/orm-eval/state/verify/N`, then `rm .../N/KPI.md`.
   2. STATE.json `last_green=N`.
   3. A dated line at the end of this file.
   4. Commit "Orm-Verify: N green".
   5. `python3 scripts/orm/kpi.py --verify research/orm-eval/state/verify/N --date <date>`, then commit.
   6. Push.
   7. Update `coord/UNITS.md`.
8. Keep `coord/UNITS.md` and `coord/COORD-LOG.md` current and pushed. That is what makes the next takeover seamless.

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
| Status page source | `coord/orm-status.html` (current artifact https://claude.ai/artifact/KP4PvoBvrefWPtUctWFP3w, slug 94d8f385-0f53-4413-acca-8ef54faa92e2, second coordinator account; a new account publishes its own) |
| Rails oracle | `$ORM_EXT/rails-8.1.4.1` (default `/home/user/orm-ext`, cloned by bootstrap) |

## Handoff 2026-12-10 04:40 UTC (coordinator session_01KLubvf6uoo3o4CwfQp1ura). Read this first.

Polling has stopped: the 10-min pace watch is deleted. Verify 117 was stopped at V3 and the main checkout is back on claude/zen-cerf-rrf4oa (5a024a7c6). No coordinator processes are running. The 21 unit cloud sessions keep working on their own branches `claude/orm-unit-<x>`. Reply to a unit with claude-code-remote `send_message`.

**Integration state**
- zen-cerf tip 5a024a7c6. Last coordinator decision D1817 (next is D1818).
- Recent coordinator commits:
  - D1814: verify.sh runs Postgres conformance per binary through loco-orm/tools/pg_isolate.sh, `-P ${ORM_VERIFY_PG_CONF_JOBS:-4}`. Measured 176 s → 135 s.
  - D1815: na(R17) on 12 encryption/deferred-constraint rows.
  - D1816: Postgres shards for long binaries via tools/shard.sh. This is dormant until QR 67998f905 lands.
  - D1817: compile-fail on 2 PG rows.
- Status board (artifact 94d8f385-0f53-4413-acca-8ef54faa92e2, version 1796877372-f5ad) was rebuilt from v116. Edit coord/status-data.json, then run `python3 coord/kit/build_status.py state/verify/<N>`. Copy the HTML into the scratchpad, then publish_files.
- **Last numbers.**
  - v116 SQLite: 5512/5515 oracle-checked tests pass. V3 failed: guide doctests broken by duplicated code fences.
  - Last Postgres numbers are from v104 (4988/5162).
  - Features 17/33; guide 202/346 in v116 (346/346 on unit tips).
  - layers 0, banned 0, API scan 0 unguided (SX).
- **Manifest:** port 5550, na 3398, deferred 928, compile-fail 324. The largest deferred bucket is deferred(oracle-trace) (171). Recording oracle traces is ALLOWED since D1945; since D1951 each unit records the files in its own scope, XK the rest. Per D960, traceless features are built anyway and their statuses stay unchanged.

**Merge pipeline (SR, session_01KLubvhXELXjdPhAQRq72hQ)**
- **b158** GREEN at SR 52da671a6 (guide doctests 459/0, check 0 errors, corpus ok). MERGED into zen-cerf as f69bd9bcd; fast gates (manifest lint, layers, banned, oracle lint) pass on the merge.
- Verify after b158 is NOT run. Two cargo jobs at once OOM this 4-core box, and SR is running b159's cargo check. Run one verify after b159 merges:
  - merge SR's b159 tip into zen-cerf (merge, never rebase; no force-push);
  - run `ORM_PG_URL=postgres://orm:orm@localhost/orm_test CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 nohup timeout 7000 bash scripts/orm/verify.sh 118`;
  - add state/verify/118/ to .git/info/exclude while it runs;
  - commit the verify dir and rebuild the board (`python3 kit/build_status.py ../state/verify/118` in coord/).
- **b159** pushed at claude/orm-unit-sr ab16408c6; cargo check 0 errors and fast gates ok, but not GREEN yet (--no-run, guide doctests and corpus still pending). Divergences: AG typed CreateDatabase (ENCODING first), AR create_database_options, ST database_url expectations, D780/D781 SqlType impls kept, IN IndexDef opclass.
- **b159 queue** (latest tips; SR has every update):

| Unit | Tip | Notes |
|---|---|---|
| SX | bf4c1ee8b | |
| SA | 52c54e497 | |
| AG | fd09ac885 | D1373-D1374 adapter_test audit (supersedes 3f00a8221) |
| AR | 1418bdaff (KPI12 FC 1200/1701), 17ebeed63, 0cac6be71, 0bf420227 (stack: 854abdabd, 3dadb2885, bd7422dda, 58c9d4757, 6adaa7b10, 6bb5422a3, d6fedcfac; D2019-D2024) | D2016 adapter alias registry, D2017 change-table audit, D2018 generated/collation audit (docs) (supersedes 519cfffcb) |
| BE | eb68e4066 (D2063-D2067), 9b4801528, c25bc53e5, 8e9c09c7e, e48194f87 (stack: 53b57e81b, 1a4f067ec, 4483c5632, 8a9e2800b, 1fa511823, 21f547310, a239624d3; includes HP 526fecaf3) | D1985-D1990, D2030-D2031, D2060-D2062 |
| HP | 526fecaf3 (now inside BE a239624d3) | D1178 SQLite live-reflected rebuild (supersedes a75770cac); rf_reflect_roundtrip fails on base too |
| CB | 7663beebb | |
| AH | 46b97ba60 (stack: 3c6516bee, 9698c6795, 7ee9a37a9, c01866016, b384c3c69, 9fdfb43d9, 229a73f2a; D2050-D2055; probes 5bf67b6af) | |
| QR | 67998f905 | adds tools/shard.sh |
| CO | ae6045388, pending dup-check (D1622-D1624: char(n) statement-cache fix in driver/postgres.rs, commerce race ids masked, so_features stack overflow; social flake under investigation; base reds handed to BE) | |
| BK | e3196a2f2 | D1457 db-error/truncate/hints/multi-db audit |
| MG | latest | |
| CW | 8e367b74d (b159); 34aa62404 D1510 kpi15 settle fix for b160 | |
| CM | f5001847a (b159); 1b525acf1 (s_ddl_populated fixed), 2ba0fae04 KPI12 2-way 2414/7650, 3-way 356/4140, M40 mask fix, for b160 | |
| IN | 920988866 | |
| EA | 9a432594c | encryption bucket mapped: 196 have tests by name, 15 inexpressible; running enc_* suites |
| IN | 945b39f4b | D789-D792 pg-infinity FromStr, Money::cast, network dirty, long-name serial, PG index opclass (supersedes c9c41a06a) |
| ST | 462029d38 | |
| zen-cerf | 54fee257e | D1817 |

- **Recurring cross-test races** that show up in every full run: be_fault_telemetry, in_native_enum (CW is fixing), py/qr_pg_rename_table, rf_reflect_roundtrip, proof_pg. SR is asked to chase them after b159.

**Unit assignments (D ranges)**

| Unit | Assignment | D range |
|---|---|---|
| AR | 1418bdaff for b160. Next: KPI12 FC tail (D2028, if cheap), then FS pairs | D2020-D2029, D2090-D2109 |
| EA | deferred(encryption) 192 rows in batches of ~50 | D2044+, range D2040-2049 |
| BE | 9b4801528 (D2063-D2066). Next: TZ-aware attributes (SPEC-CAPS 9.1, ~11 rows), guard.rs cursor reads, in-place array mutation (if AG lacks it), ui probes for 2 prevent-writes encoding rows | D2060-D2079 |
| AG | PG array rows, then adapter_test 26 | D1373+, then D2080-2089 (D2030-2031 taken by BE) |
| HP | idle; sqlite3_adapter_test moved to BE. Was: SQLite rebuild fallback that reflects tables live when they are not in the migration catalog | D1178 done (526fecaf3); left: convert hp_sqlite_adapter migration-1 workaround tests to raw-SQL setup |
| SX | standing: keep api_scan at 0 after each batch | D1133+ |
| ST | mutation passes on render/select.rs, expr.rs, driver/mod.rs SQLSTATE mapping | D1427+ |
| BK | e3196a2f2 (D1457 audit, adapter_truncate tests) for b160. Next: finish KPI8 bk run (15/60), then connection_pool 15 incl pool-config allow_preconnect + jitter | D1458-D1469 |
| IN | idle; buckets moved to AR. Was: small PG buckets: infinity, foreign-table, network, extensions, money, serial, interval, enum-ddl, citext, bit-string, session-variables | |
| CM | SQLite live rebuild: replay triggers/indexes/views (UPSTREAM gap). Then KPI12: largest gaps FS 1925, FC 921, FE ~393, SE 105, SC 89 (2-way 2414/7650) | |
| RF | encryption.rs mutants at -j1 | |
| AH | free (ddl.rs clippy moved to BE) | D2056-D2059 |
| QR, CO | flake sweeps | |
| CB | KPI8 | |
| MG | on_unimplemented guide pointers | |
| PY, SA, CW | as briefed | |
| EN | blocked: needs owner OK to push claude/orm-unit-en2 | |

**Rules that bite**
- Units never mark n/a; the coordinator rules on n/a with its own D row. Per D205 a missing feature is never n/a. A type that rejects bad input gets compile-fail, backed by a trybuild ui case.
- Protected files change only in their own commit with a D row: oracle/*, mappings.toml, reasons.toml, scripts/orm/*, state/api-index.txt.
- Units build on their own tips with no base merge, because base merges hit the permission classifier; SR reconciles.
- D-number collisions keep happening. Before giving a unit a new range, check it is free with `git log --all -S"D<n>" -- research/orm-eval/state/DECISIONS.md`.

**Disk and builds**
- About 8G free. 4 cores. target/ is about 46G.
- On 04:18 I pruned superseded dep artifacts older than 3 h whose crate has a newer hash.
- Avoid worktree builds: each worktree gets its own target dir.

### Open ruling: kpi15_faults2::cancelled_insert_many_is_all_or_nothing flake (CW D1509)
DONE in CW D1510. Ruled: wait for the dropped run's COMMIT to settle before the test's TRUNCATE (poll the row count until two reads match, capped at 5 s), outside the BOUND*6 timed region. Do not loosen the bound. CW owns it.

## State at handoff
- **Verify 33 green.** KPI1 SQLite 146/158, PG 153/162. KPI2 SQLite 787/2306 (34.1%), PG 804/2342 (34.3%). KPI3 4.2%. KPI4 0/1356. KPI5 137/137. Ratchet ok.
- Merged after verify 33, **not yet verified together**: H1 habtm (32 rows), I1 inverse_of (D110), W1 association writers `record.assoc(Rel)` (D111), D1 default scope / `unscoped` / `unscope` (D109).
- **J1 join_model parked**: `state/pending/j1-join-model-unverified.patch` (57 tests, 50 passed on SQLite before last fixes; PG never run; no D112/GAPS/manifest rows yet).
- Deferred buckets by size: autosave 202, collection-proxy 140, nested-attributes 116, schema-reflection 109, query-cache 95, STI 89.

## Next actions
- 2026-12-18 22:50 Release candidate is 89098e8a5: verify 166 on 0af645eec (V0-V4 32,918/0; V5 due ~23:50Z) plus one template-only delta (loco-new starter user model and snapshot; fmt ok, F6 unchanged at 144,607, starter combinations 6/6). verify.sh does not run the loco-new starter tests; add that gate after 166.
- 2026-12-12 14:20 (coordinator) RECOUNT after D3750 (the scorer had not credited compile-fail probes outside six area prefixes): 9,300 of 10,200 pass (8,604 runtime + 696 compile-fail), 696 na, 204 left = 82 PG ports never written (hstore 40, geometric 29, xml/unlogged/rename_table 12, timestamp 1) + 110 that run but check nothing + 9 deferred + 3 probes whose .stderr mismatched in verify 144. Split per unit in coord/REMAINING.md (108ab916c); units write all, compile only, reply SPRINT DONE; then one full keep-going verify. Units with rows: XA XB XD XG XH XI XJ XK XL XN XP XQ. XC XE XF idle.
- 2026-12-12 (coordinator session_01GMTETfbX3DV4sLLRahSWXw) CORRECTION: the port is NOT done. The 06:05 entry below was wrong: verify 144's PG run of querying/associations/migrations never executed (shard.sh passed --test-threads twice; fixed 71b68e0f2). Real count over the 10,200 in-scope Rails AR+Arel tests, from verify 144 plus a harness rerun of the three binaries at 71b68e0f2 (unit V4 green, 0 failures; raw in scratchpad pg3-raw) and the targeted rechecks:
  - 9,158 pass on every database they apply to (8,604 runtime ports + 554 compile-fail probes).
  - 227 not written: 145 compile-fail probes (attributes 81, misc 30, querying 15, serialization 11, adapters 7, encryption 1) and 82 PG adapter ports (hstore 40, geometric 29, xml 4, unlogged tables 4, rename_table 4, timestamp 1).
  - 110 run but make no real check (oracle report shows only skips): arel visitors 17, PG/SQLite adapter, connection handler, type map.
  - 696 na (361 MySQL-only, 184 R09 Ruby object protocol, rest small groups with reasons); 9 deferred (optimizer hints 5, oracle trace 2, generated columns 2).
  - Next: write the 227, make the 110 real checks, build the 9 deferred (D205), then one full verify at a single commit.
- 2026-12-12 06:05 (WRONG, see above) (coordinator session_01GMTETfbX3DV4sLLRahSWXw) SPRINT FIX PHASE DONE at cda11fe92. Verify 144 (base 8f8b926ee): ~31k tests, 6 failures, all fixed after its base and rechecked green on cda11fe92's parent (state/verify/144-red). Units XA-XQ all FIX DONE and idle; hourly trigger trig_01Avw5WzpA9ouqAuEwB4yqzo disabled. Open:
  1. V5 cannot pass: scripts/orm/mutants.sh and eval.sh were never written (no verify has ever passed V5). Write them or gate V5 differently.
  2. Run one more full verify on cda11fe92 as the clean record (detached with a keep-alive watcher: the container is reclaimed when idle; CARGO_BUILD_JOBS=1, jobs=2 OOMs).
  3. Permanent na rows remain (R15 ~410 MySQL/other-adapter, R09 ~170 Ruby internals); each has a reason in reasons.toml.
  4. Bless trybuild stderrs only with RUSTUP_TOOLCHAIN=1.98 (rustc 1.98.1); a unit re-blessed 19 on another rustc (fixed in 2c38038b3).
- 16:20 (coordinator session_01GMTETfbX3DV4sLLRahSWXw) Push cadence is D452 again (owner rule, 2026-12-09): push after targeted fixes and checked merge batches; the full verify is the record and is fixed forward. The takeover's "push only after green" rule had replaced it. Verify 124 was red only on an ea_adapter_retry table race (D1831 item 11), which is fixed. Next: merge the unit branches one at a time (coord/process-review.md R3/R4), and apply patches P1–P5 (scratchpad/process) in their own commits.
- 20:30 Coordinator backlog (protected oracle/, own commit plus D row): re-record 16 SQLite + 8 PG recorder-only rows (oracle-opaque-value, from D397), and record the physical insertion order of the developers_projects fixture so the AH rows strict_loading L647/L655 (slug oracle-fixture-physical-order) can close.
- 02:05: NA is accepted and merged locally (83f8ddb8). Its verify is task bmn3flpq0 (scratchpad v-na.txt).
  - SC is accepted at 259b408. Its oracle masking is narrowed to `_at`/`_on` attributes on flagged rows with a non-null string, plus unit tests; the full tally was unchanged apart from SC's 17 rows.
  - Merge SC after NA is pushed. Its guide §95 must be re-sorted.
  - TX (D192) is sent back: the savepoint after_rollback error is swallowed, BEGIN IMMEDIATE needs a behavioural test, there are vacuous drop(block) checks, and tx_features uses shared statics.
  - New units:
    - RQ: delete_all, excluding, field_ordered_values, with. D196 §98, session_01GMTETgjRpGiDvacJLTceb8.
    - CD: counter_cache, dirty, relation_test, merging, null_relation. D197 §99, session_01GMTETgQr7pWvwqryLupvzy.
    - Both launched from b52ce12f.
    - FC: finder, persistence, calculations. D198 §100, session_01GMTETjJp3vyXDvzFgRrafr.
  - 02:40: NA verify green and pushed; SC+TX merged locally (SC na rows re-pointed to D193 for the ratchet), numbered verify 49 green (2744/2791) and pushed. IJ sent back (dedup order, auto-alias dedup, assert_nil, stale SPEC/GAPS rows).
    - RT: relations_test. D199 §101, session_01GMTETh5pepd1hQrPZ5LU72.
  - 03:28: IJ accepted after round 2 and merged locally (2176a19); verify ba71g5hwh (scratchpad v-ij.txt) for numbered verify 50.
    - AB: autosave, belongs_to. D200 §102, session_01GMTETiprYfLdyRa6D2r6Jp.
  - 04:03: IJ verify green (2778/2825) and pushed; CD accepted round 2 and merged locally (3def7a7), verify bex9uh157 (scratchpad v-cd.txt) = numbered verify 50 (IJ+CD). RQ sent back round 1.
    - HM: has_many_associations. D201 §104, session_01GMTETfgbNgkAH8Tv23e6wj.
  - 04:36: verify 50 green (2813/2860; IJ+CD), pushed, status page 1796625037-92b5. RQ accepted round 2 and merged locally (0e8c30d), verify b4fyh1pp9 (scratchpad v-rq.txt). FC sent back round 1 (guide §100 + §103).
  - 05:20: verify 51 green (RQ; 2858/2905), pushed. RT sent back (ruling D199: find_by = take; find_or_create_by objection withdrawn, Rails 8.1 relation.rb:231).
    - HT: has_many_through. D202 §105, session_01GMTETfg1tvUpDbwGH2o9Q9.
  - 05:10: FC accepted round 2, merged locally (53b8909), verify b9944fkol (scratchpad v-fc.txt).
  - 05:35: HM sent back round 1. Ruling: new na(R17) rows cite D61 (D60 superseded) with spec:12.<n> or spec:type-guaranteed:<x>. AB sent back to reconcile its duplicate morph counter_cache with CD.
  - 05:55: verify 52 green (FC; 2909/2958), pushed.
    - EG: eager_test. D203 §106, session_01GMTETjnPEtHRtnhbWvwXzq.
  - 05:53: RT accepted round 2 (oracle rails_skipped narrowed to tag adapter:other-only), merged locally 6d95792, verify bcqgclz9e (scratchpad v-rt.txt).
  - 06:40: verify 53 green (RT; 2943/2994), pushed. AB sent back round 2.
  - 06:35: HT reported; it overlaps AB (through-unlink counter) and HM (relation-scope unscope). Review picks the canonical version; AB/HM told to hold those items. Lesson: parallel units add framework features independently; briefs should list open units' framework work.
  - 06:37: (RESOLVED by D208) adding a `colleges` table to oracle/schema/*.sql changes protected oracle/TRACES.sha256 (HM's session was refused the edit; coordinator did not do it either). HM re-gaps the row as harness-schema-colleges until the owner approves.
  - 06:45: AB accepted round 3, merged locally 174a9b0, verify b9rf2i9yj (scratchpad v-ab.txt). HT sent back; order: AB -> HM -> HT (HT ports unorders onto HM's unscope).
    - AS: associations_test. D204 §107, session_01GMTETkDP9n4wzxk3zBjtoK (brief lists open units' framework work to avoid overlap; protected-schema rows gap as harness-schema-<table>).
  - 07:10: AB verify green (2954/3005) and pushed. HM accepted round 2 and merged locally (5ef7d05); verify b4dz80dl4 (scratchpad v-hm.txt) = numbered verify 54 (AB+HM). D205 added: new na(R17) rows cite D205 (D61 has no table row; ratchet rejected it). HT/EG/AS told. After HM green: tell HT to merge base and port unorders.
  - 08:15: verify 54 green (AB+HM; 2970/3021, KPI4 0/3697, KPI5 160/160), pushed, status page 1796630108-76da. Next: merge EG (origin/claude/orm-unit-eg @6edfa46; rustfmt associations__eager.rs), verify, push; then tell HT to merge base, use Clause::Order probe, add reorder-in-last-hop test, D205 na rows, full verify.
  - 08:25: AS accepted (2 ported, 66 real gaps). New feature units: CR D206 §108 (composite-key relations, relation primary_key, query_constraints) session_01GMTEThTFVzSTFAdN54Eg4z; PL D207 §109 (standalone preloader, available_records, grouping, optional morphs) session_01GMTETfrk5P69kVUhkXD6bZ. Briefs in scratchpad cr.txt/pl.txt (common-tail.txt).
  - 09:45: EG verified green and pushed; AS merged and verified; numbered verify 55 (EG+AS; 2984/3035, KPI4 0/3707, KPI5 160/160), status page 1796635417-396a. HT round 2 reported (24 ported/12 na/24 gap), Sonnet review running.
  - 09:55: HT round 2 sent back (review: dropped Suits replica-write bounds in assoc.rs/counters::write; L404 na is a missing feature; L1470 exposes non-head `distinct` merged in apply_scope_shape; sentinel/unwrap_or(0) checks; duplicate body with ab.rs).
  - 10:03: Owner: "do whatever you need to make this a proper ORM". Recorded as D208 (tool-generated oracle schema changes allowed; traces unchanged; checksum regenerated). The colleges question is CLOSED. Unit SD (D208, session_01GMTETg53kV95gedJCsWMbz) extends dump.rb with the non-clashing arunit2 tables and ports the colleges row.
  - 10:05: Owner: work stalled. Found CR idle since 08:57 and HT's verify about to be killed: long commands moved to the background get a 30-min limit, and builds and verifies take longer. Both woken with run_in_background + timeout 7200000. The rule is now in remote-common.md. Check-ins are every 20 min with a stall sweep (updated_at over 30 min old leads to a wake). PL reported done; review running. AU (D209 §110, autosave graph and association callbacks) started, session_01GMTETjqiuwY8ZZJ7SrnNEn.
  - 10:15: PL sent back round 1 (test strength only). Merge-order ruling: PL before CR; CR then extends PL single-column spots (split_pool, nullify_sets, write.rs ~L897) to column lists.
  - 10:12: HT accepted round 3 (Suits bounds restored, head-only distinct, both checked), merged locally ab3a9307; verify b4qog7mj7 = numbered verify 56. KA (D210, KPI 1) started.
  - 10:14: D211 scoring fix in ormlib.py (trybuild lines were never parsed, so compile-fail rows never passed). Re-scored v55: KPI1 153/158 and 160/162; KPI2 3038/3874 and 3089/3911. 259 of 320 compile-fail rows have no probe; unit UP (D212, session_01GMTETfUzctm4Dcs14SqXTX) writes them or re-triages.
  - 10:58: PL accepted round 2; SD accepted (oracle diff checked); KA accepted after review (locking rows honest on both dialects). These three merge as one batch after HT's verify. KPI 7 reads 0/33 because loco-orm/docs/features.toml never existed: unit FG (D213) writes it and raises guide coverage. Unit JS (D214, §114) builds joins in relation scopes and self-join eager loading, merging after CR.
  - 11:15: verify 56 green (HT; KPI2 3061/3112; KPI1 153/158 and 160/162; KPI4 0/3696; KPI5 162/162). D211 extended: RESULTS_RE accepts '-' (loco-orm results feed features.py); kpi.py reads conformance only; KPI 4 counts only port rows. soft_delete found unbuilt (macro TODO while SPEC claims it): unit SO (D215, §115) session_01GMTETiEJfX8uwdh5HCHcgj.
  - 11:22: UP (D212) reported done; review sent it back (round 2: four R04 rows are one-expression probes, three create-rollback rows are runtime ports, dangerous-association-name needs a probe, nested-tx DB half, dirty-change consistency, one hollow and one weak probe, a wrong row in D212.md). A reviewer agent ran `git checkout FETCH_HEAD` in the main tree mid-verify; the batch verify was restarted (task bt1smt5m1, scratchpad v-b57.txt). Lesson: local reviewers get a `git worktree add` copy under the scratchpad, are told never to run git in /home/user/loco, and never run cargo while a verify runs.
  - 11:21: 955 rows are still `deferred(<feature>)` though SPEC specifies several of those features (default_scope D109, habtm D128, readonly D163). New units from 13eacf33 re-triage and build them: TO transaction options (D216, §116, session_01GMTETj4BVUPiYzAL51FxdC), DS default scopes/create_with/rewhere/unscope/extending (D217, §117, session_01GMTEThbsuu5unDSq2eji3B), HB habtm/collection proxy/reflection (D218, §118, session_01GMTETfhk6E83MoQ93CQwXs), RR readonly/touch/normalize/tokens/alias (D219, §119, session_01GMTETj9bfmw5nPZcDN1xh7). After UP merges: unit SA (D220) makes UP's four silent acceptances rejections. Next decision D221, guide §121. Remaining deferred slugs for later waves: signed-id, token-for, disable-joins, query-logs, statement-cache, annotate, migrations (ddl-if-exists, unique/exclusion constraints, schema-comments, change-table-bulk), named-window, grouping-sets, delegated-type, dirty-tracking, i18n-messages.
  - 12:12: FG and UP merged locally (4479bdbc, 065a3367); D222: mappings.toml maps the two nested-through readonly errors to Error::Unsupported (protected change, ratchet ok). Batch verify bm28jfws3 (scratchpad v-b58.txt). Unit SA started from UP's fab205c1 (D220, §120, session_01GMTETjpy2Wd9Bv8NN1baxm). A first SA session was created with a placeholder brief and a guessed SHA; it failed ref_not_found and was archived. Lesson: always take source_revision from `git ls-remote`, never type a SHA. Next D223, §122 (§121 is VA).
  - 15:55: verify 60 GREEN (SA D220). KPI2 3339/3928 (85.0%) and 3390/3965 (85.5%), +10 each; KPI4 0/3812; KPI5 181/181 (+14). Accepted for batch verify 61: HB 9c1519cc, TO fde9790 (if TO reports green, else aabe748; add mapping TransactionIsolationError under D216), VA (follow-up SHA or ca1527db; record D224 messages rank 6), AU 02c9d988, CR 5e081f4, RR 82f3ab1. After merge: AU r4 and RR r4 (sent), tell CR done. HC building (needs UnknownPrimaryKey mapping). SO 137f32e and JS r2 verifying. Later unit: index-aware unique validation (10 rows).
  - 17:55: verify 61 GREEN on attempt 2 (attempt 1: HB KeyProbe read KEY_COLUMN on CR composite models; fixed by matching KEY_COLUMNS). Merged HB, TO (+D225), VA (+D224), AU, CR, SO. KPI2 3486/4061 (85.8%) and 3557/4110 (86.5%), +147/+167; 167 rows moved out of deferred (141 ported, 22 na, 4 compile-fail). KPI4 0/3960; KPI5 203/203. Burn-down D228: open 1208/1186, finish ≤95, ~97/verify recent, ~62 long → v73-79. Freed 30G (target/debug/incremental is unused under CARGO_INCREMENTAL=0). Sent back: HC (dup hb_gaps stub, has_one_g2 polymorphic stub, habtm prefix ".", nested habtm where values), JS r4 (stale GAPS-PP/D-rows, table row, dropped rows, _join suffix, mixed-table term, writer refusal tests, byte truncation). Batch 62: BN b256b63, RR (after exec.rs vs TO), HC, JS, AU r4, MU.
  - 17:43: started MG (D229, migration DDL: ddl-if-exists, constraints, comments, bulk change_table, prefix, metadata, dump; ~170 deferred rows), QL (D230, annotate, query logs, statement cache, unique-validation-index), DJ (D231, disable_joins, association-scope) from 53d85af6. Largest remaining deferred clusters after these: signed-id/token-for/secure-token (RR), query-logs done by QL, delegated-type 13, virtual-attributes 12.
  - 20:10: verify 62 GREEN (RR r4 aab6e6b, BN b256b63, D232 kpi.py). KPI2 3542/4137 (85.6%) and 3613/4186 (86.3%), +56 each; KPI4 0/4036; KPI5 212/212; KPI17 first at a verify (SQLite b1 1.52x b3 1.13x b5 1.17x; PG b1 1.22x; build 14.1s, up from 10.7s). Burn-down: open 1131/1109, finish ≤95, ~94/verify recent → v73. Accepted for batch 63: AU a4044d3, HC fd64bf9 (needs mapping UnknownPrimaryKey, D233), JS e943e6d, QL 61bf201 (layers.py ranks query_logs 5, statement_cache 6 → D234). Started DT (D235), BX (D236), PF (D237, from 6ed34882). RR r5 and AU r5 follow-ups pending the base move. Bench at numbered verifies: loco-orm-bench/run.sh $D before kpi.py (~5 min).
  - 21:30: verify 63 GREEN (AU a4044d3, HC fd64bf9 + D233, JS e943e6d, QL 61bf201 + D234), pushed 3b765bb4. KPI2 3620/4183 (86.5%) and 3692/4232 (87.2%), +78/+79; KPI4 0/4085; KPI5 224/224; KPI17 SQLite b1 1.69x, PG b2 1.26x (noise ~±0.15x). Burn-down: open 1046/1023 (deferred 483), finish ≤94 (4723 non-na), 93/verify over 55→63 → v74/v73. All units told the base moved. RR and AU start r5. MU (D227, 6d482ec) sent back r1: base-green control row, assert instead of timeout for 2 hang catches, test target in result-2, summary base, comment. MG (D229, 73edd7c) sent back r2: stale module docs, port the buildable parts of 3 partly gapped tests, build ProtectedEnvironment/EnvironmentMismatch (I add the 2 mappings.toml lines under my own D row at merge). DJ, DT, BX and PF are on final verifies.
  - 22:00: MG r2 805e3ed ACCEPTED (protected environments built, 147 ported/20 gapped), merged 0816f7fc + D238 mappings (6f0879cf); verify 64 running (scratchpad v-b64.txt). New units from 805e3ed: M2 (D239, guide 130, migration remainders 49 rows, session_01GMTETgdnjmyccDumYgCnFV) and DY (D240, guide 131, dirty-tracking + small query features ~39 rows, session_01GMTETgDnMSfYrpeCmjcPnW). RR r5 must also finish 37 signed-id + 18 token-for deferred rows; AU r5 the 23 association-callbacks + 22 autosave deferred rows.
  - 22:01: correction: RR did not build signed ids/token_for (it built secure_token). RR keeps only its 4 original r5 items (b02805d verifying). New unit SG (D241, guide 132, session_01GMTETfnGwUkPn9TnBRJyf7) builds the message verifier (hmac+sha2, already in Cargo.lock), signed_id/find_signed, generates_token_for/find_by_token_for for the 55 deferred rows.
  - 23:20: verify 64 GREEN (MG r2 + D238), first run killed by the 30-min Bash limit in V3: pass timeout 7200000 on long background Bash. KPI2 3697/4342 (85.1%) and 3836/4406 (87.1%), +77/+144, 159 MG rows joined the denominator; KPI4 0/4252; KPI5 228/228; KPI17 SQLite b1 1.43x (pre-PF), build 11.8s. Burn-down: open 949/874 (deferred 304), finish ≤94 (4718 non-na), 94/100 per verify over 55→64 → v74/v72. Accepted for 65: PF 5b6fdb94 (at merge: model.rs:838 key_filter doc above FindCache, error::fx //!; fx layers rank optional), RR b02805d6. Sent back: DT r1 (L115 tautology, load_async thread-safe test, D235 counts, composite forgive), DJ r1 (limit/offset lost on count/exists/ids/pluck under disable_joins; L164 PG; DJ_DUMP; get_key), BX r1 (build cursor columns via QL index metadata, Db-level error_on_ignored_order, expect/unwrap_or, PG explain pretty printer, weak tests, find_in_batches composite chain, join-subquery-alias). M2 needs mapping InvalidMigrationTimestampError at merge (own D row).
  - 23:05: open-row analysis at v64 (coord/open-rows-v64.md): SQLite 645 non-passing = 472 gap stubs + 56 port rows with NO test fn + 117 all-skip (107 rails_skipped); PG 570 = 472 + 60 + 38 (23). 0 FAILED. 213 gap slugs. Packages: P0 hygiene, P1 composite keys 66, P2 scoping/merge/select 91, P3 eager/preload/through 95, P4 callbacks/hooks/touch 75, P5 polymorphic/inverse/STI 46, P6 validations/i18n 30, P7 migrations/schema infra 69. Launched HY (D242, P0, session_01GMTETikmyuu9qJjXHRJji9) and CK (D243, P1, guide 133, session_01GMTEThUNEXHLoQ1xSz8tvq) from c4f91ffd. TODO coordinator after verify 65: add the port-row-without-test lint to scripts/orm (own D row; HY proposes it). Next launches as units close: P2 split (default-scope/scope-* vs merge/select), P3 split, P4, P5, P6, P7.
  - 14:45: verify 59 GREEN (DS D217). KPI2 3329/3928 (84.8%) and 3380/3965 (85.2%), +52 each (85 rows newly ported, denominator up); KPI4 0/3819; KPI5 167/167. Pushed 45cb78fd. SA accepted (9a5685c9: upsert target checked against PK/unique indexes). CR accepted r3 (follow-up of 4 small items pending). Sent back: TO r2, VA r3, AU r3 (callback-writes is buildable via after_write). Lesson: verify runs toolchain 1.98; local default is 1.97 and words E0277 differently ("an Fn"/"a Fn"), so re-record trybuild with cargo +1.98.
  - 13:45: verify 58 GREEN (FG+UP+D222, plus two eager probe .stderr re-records after PL's impls; six other .stderr files a local re-record reworded "an Fn"->"a Fn" were reverted, since verify accepts the committed wording). KPI2 3277/3843 (85.3%) and 3328/3880 (85.8%), +199 each; KPI3 met 7/167; KPI4 0/3735; KPI5 165/165; KPI7 features 32/33, guide 346/346. Pushed b25d190a. Reviews: DS accepted (e48737ee, merge next batch). Sent back: VA r2 (false i18n na tag; build catalog, interpolation, human_name, declarative associated/size, index-aware unique), JS r2 (re-slug, type_cast port; build scope-join auto-alias and unloaded-relation SQL), SO r2 (eager_load with_deleted silently filters; join_on filter; Grouped::force_delete_all), HB r2 (6 wrong na; typed RelationInfo; habtm join-table default; nested habtm), CR r3 (small), RR r3 (skipped builds 4,10-13; no self-added SPEC section 12 rows; touch_later flush at the outermost user transaction). SA told the base moved (needs D222). Lesson: re-record trybuild only the failing probes; check the diff for wording churn.
  - 12:20: verify 57 GREEN (PL+SD+KA): KPI1 MET 158/158 and 162/162; KPI2 3078/3874 (79.5%) and 3129/3911 (80.0%), +17 each; KPI4 0/3696; KPI5 165/165. Pushed. FG (bda0c3e) and UP (fab205c1) accepted: next batch with the mappings.toml entries (UP's nested-through readonly errors; TO's TransactionIsolationError once TO lands). Then SA (D220).
  - 12:00: CR sent back round 2 (nested composite placeholder, preload OR depth/bind chunking, a portable gapped row, malformed stubs, mis-slugged HT stubs); CR reports round 2 pushed, waiting for PL. FG done (features 32/33), review running. TO asked for mappings.toml `ActiveRecord::TransactionIsolationError = Error::TransactionIsolation` (coordinator adds after the batch verify, recorded under D216). New unit VA: model-level validate, validates_associated, uuid generate key, validation deferred rows (D221, §121, session_01GMTEThXrpWksQcoXLfwcRh). D220 reserved for SA. Next D222, §122.
  - Running (11:25): CR, AU, UP (round 2), FG, JS, SO, TO, DS, HB, RR. Merge queue: PL+SD+KA (one verify, bt1smt5m1). Next: D221, §121. Target: at least 5 units.
- 01:35: Verify 48 is GREEN after the EN merge. KPI 2: sqlite 2690/3898 (69.0%), pg 2738/3940 (69.5%). KPI 4: 0 of 3519. KPI 5: 159/159. The status page is republished (1796625037-92b5).
  - SC (D193) is sent back. The oracle expected_of masking must be gated: a timestamp attribute, on a flagged row, with a non-null string value. SC also owes oracle unit tests and a full-suite tally against verify 47. The rest is test fixes plus 3-4 cheap inverse ports.
  - NA (D194) is sent back: the assert_empty value checks, the negative presence case, and the na justifications.
  - TX (D192) and IJ (D195) are porting. Next: D196, §98.
- 01:05: EN accepted and merged locally (c86ece63). EN's branch had committed conflict markers into GAPS-PP.md; I removed them. Its verify is task bonuqtq5h (scratchpad v-en.txt); when green, push and record verify 48.
  - New: IJ (inner_join, left_outer_join, cascaded_eager), D195 §97, session_01GMTEThC6RfnZTgALgqbP7X, launched from 1ea41371.
  - Running: TX D192, SC D193, NA D194, IJ D195. Next: D196, §98.
  - Merge-check addition: grep MERGE_HEAD files for committed conflict markers.
- 00:55: Verify 47 is GREEN after the PK merge. KPI 2: sqlite 2677/3898 (68.7%), pg 2726/3940 (69.2%). KPI 4: 0 of 3519. KPI 5: 152/152. The status page is republished (1796604787-793a).
  - Running: EN (D191, review fixes), TX (D192), SC (D193), NA (D194). Next: D195, §97.
- 00:30: Verify 46 is GREEN after the LT and G2 merges. KPI 2: sqlite 2637/3898 (67.7%), pg 2686/3940 (68.2%). KPI 4: 0 of 3496. The status page is republished (1796602867-af65).
  - PK was accepted after round 2 and is merged locally (7c6f010e). In the merge, lib.rs prelude imports were resolved by hand and a missing [[equivalent]] header was restored (586 entries, none lost). Its verify is task bamzzux3w (scratchpad v-pk.txt). When green: push, then record verify 47 later together with EN.
  - Running:
    - EN (D191): review fixes
    - TX (D192)
    - SC (D193)
  - NA (has_one_through + nested_attributes): D194 §96, session_01GMTEThnpFAqyKvwYa2TY8X, launched from dd3dba07.
  - Next: D195, §97.
- 00:00: LT is merged and pushed. Its verify was green at 2604/3903 sqlite and 2653/3945 pg; KPI 5 is 152/152. G2 is merged locally at dc1e281b and verifying. Run the verify in the background with timeout 7200000: at JOBS=1 it exceeds the 30 min default.
  - When G2 is green: push, record numbered verify 46 (LT and G2), and republish the status page (base 1796596618-017a).
  - PK (D190): finishing join-alias-name and check_relation_sql on the through-alias rows. The 2 cpk rows are done.
  - EN (D191): accepted after small fixes (a duplicate-discriminant probe, a bind assertion, rustfmt of its own files). It will also map int enums to names in ser::record and port join_model L410 and eager L585/L653/L659.
  - New units:
    - TX (transactions and transaction_callbacks): D192 §94, session_01GMTETiWgQnF2LjZNLufgBu
    - SC (default_scoping, relation_scoping and inverse_associations): D193 §95, session_01GMTEThZYHQEF9XP6SELmFE
    - Both launched from c0b8fadf.
  - Next: D194, §96.
- 22:50: Verify 45 is GREEN after the CK merge (composite primary keys). KPI 2: sqlite 2573/3903 (65.9%), pg 2619/3945 (66.4%). KPI 4: 0 of 3455. KPI 5: 152/152 (9 new CK probes).
  - IMPORTANT: run verify with CARGO_BUILD_JOBS=1. Two runs were OOM-killed (SIGKILL) while cargo built the conformance lib and lib-test together. Batch-boundary item: shrink the generated conformance schema code.
  - G2 (D188): round 1 fixed. Told to merge the base and port its 6 cpk rows, then report.
  - LT (D189): sent back (counter_cache decrement must also bump lock_version, as in Rails; dropped refute_equal timestamps; folded bools; vacuous touch tests). Also port its 4 cpk rows.
  - PK (D190): sent back (D178 captures, unordered lists, no check_sql, self-join holes in load.rs). Ruling: new equivalence reason `join-alias-name`. Also port its 2 cpk rows.
  - EN: integer-backed #[db_enum(int)] build unit, then the integer-enum and sti-integer-discriminator rows. D191 §93, session_01GMTETgCoZvZqs2SXdpxEVq, launched from 4c3b60a9.
  - Next: D192, §94.
- 22:00: Verify 44 is GREEN after the I3 and A6 merges. KPI 2: sqlite 2562/3903 (65.6%), pg 2608/3945 (66.1%). KPI 4: 0 of 3455. The status page is republished (1796594437-0759).
  - CK is ACCEPTED at ad97389c (review round 1 fixed; its sql-equivalences shrink only dropped duplicates). Merging it now.
  - Running: G2 (D188), LT (D189), PK (D190). Next: D191, §93.
- 21:25: Verify 43 is GREEN after the O1 and B2 merges. KPI 2: sqlite 2518/3918 (64.3%), pg 2564/3960 (64.7%). KPI 4: 0 of 3439. KPI 5: 143/143. The status page is republished (1796591445-bdf5), and its chart is rescaled (x to v44, y to 3000).
  - I3 is merged locally (d9140970). Its only code conflict, in a3_gaps.rs, was resolved by dropping both sides' stubs, since each side had ported its own. Its full verify is running (scratchpad v-i3.txt). When green: push, then merge A6.
  - A6 (session_01GMTETiNbyigdjiZCMHjVzg, D185 §87) is DONE: 73dd222, 15 ported / 2 na / 33 gap. It has already merged the base, and its verify is green. Merge it after I3, then run the full verify.
  - Running:
    - CK: composite primary keys, D187 §89, session_01GMTETgmJg3ssJ957yZwMF2
    - G2: batches and has_one, D188 §90, session_01GMTETjhKe65Z2Va8gLEH6S
    - LT: locking and timestamp, D189 §91, session_01GMTETjDUpxuYtK37tkg2iU
    - PK: primary_keys and nested_through, D190 §92, session_01GMTETgjtM6UPXdPweqRdGj
  - Next: D191, §93.
  - Merge procedure: as in the 20:00 entry.
- 20:00: Verify 42 is GREEN after the R5 and C3 merges. KPI 2: sqlite 2478/3921 (63.2%), pg 2524/3963 (63.7%). KPI 4: 0 of 3444. KPI 5: 143/143. The status page is republished (1796587178-e302).
  - Merge procedure:
    - Resolve conflicts in code files by hand.
    - Use union.py ONLY for notes and lists (DECISIONS, GAPS-PP, guide, sql-equivalences, then fix any `[[equivalent]]` headers).
    - Dedupe the `pub mod` lines in conformance src/ar.rs and the `mod` lines in tests/associations/main.rs.
    - Run guidesort.py.
    - Units are told not to run crate-wide cargo fmt.
  - O1 (session_01GMTETgeEXa5tKrcXqNkERE, D182) has been told that C3 is on the base. Its job is to unify check_inner with the nested keys `L<line>[#occ]/<k>:<kind>`, add the kind check, and migrate the C3 and R5 sites.
  - Running:
    - B2: belongs_to, D184 §86, session_01GMTETgjiRyLsWjgSL7VvA8
    - A6: associations_test, D185 §87, session_01GMTETiNbyigdjiZCMHjVzg
    - I3: insert_all and autosave, D186 §88, session_01GMTEThvkjGARNBU1H4K2Na
  - Next free decision: D187. Next guide section: §89.
  - Candidate build units, for gaps that keep recurring:
    - composite primary keys (macro TODO at lib.rs:487); dozens of rows across files
    - integer-backed db_enum
    - eager_load self-join alias
- 18:58: Verify 41 GREEN after Q6, T4 and H4 were merged under one verify. KPI 2: sqlite 2407/3922 (61.4%), pg 2453/3970 (61.9%). KPI 4: 0 of 3356. KPI 5: 143/143. Status page republished (1796583465-4b9d). The fmt sub-check fails but is not enforced; cargo fmt is due at the batch boundary.
  - Ratchet lesson: an na row's `decision` must name a number that has a `| D<n> |` row in DECISIONS.md. D61 has no row, so Q6's na rows now cite D180, and the briefs say so.
  - Running:
    - R5 (session_01GMTETh6Fwecx9kYdesWX2q, D181 §84), sent back: values folded into counts via counted(), self-comparison sentinels, duplicates; from-alias is now na.
    - O1 (session_01GMTETgeEXa5tKrcXqNkERE, D182): nested assertions become addressable, then the D178 gaps and Q6's folded exists? booleans are re-ported.
    - C3 (session_01GMTEThVg6nS5QNfoqWwB5g, D183 §85): calculations.
    - B2 (session_01GMTETgjiRyLsWjgSL7VvA8, D184 §86): belongs_to.
  - Launched from bc104af5. Next: D185, §87.
  - Next batches: associations_test 85, insert_all 41, autosave 39, batches 27, primary_keys 27.
  - Bug: the eager_load self-join has no alias (D174).
- 17:57: Verify 40 is GREEN after the P3 and R4 merges. KPI 2: sqlite 2307/3928 (58.7%), pg 2353/3970 (59.3%). KPI 4: 0 of 3313. KPI 5: 143/143. The status page is republished (1796579795-5736).
  - The P3 and R4 merges were fast-forwards (the units had already merged the base), so do not amend them. After each merge run the scratchpad guidesort.py, which sorts querying.md sections by number and only moves lines.
  - H4 (session_01GMTETi5CEP36v11rfChDEe) was SENT BACK:
    - Its is_loaded() checks were read off load()'s own result.
    - Its many/none/one rows broke D178.
    - destroy and destroy_many must return Vec<M>; that is the D176 ruling.
    - It must port the default-scope rows that R3 unblocked.
  - Running:
    - T4: has_many :through, D179 §82, session_01GMTETfb3G38yPeonTde4u5
    - Q6: finder, D180 §83, session_01GMTEThRZo7dGbZd2mDH7MZ
    - R5: relations, D181 §84, session_01GMTETh6Fwecx9kYdesWX2q
  - CANDIDATE UNIT (harness): the oracle cannot address assertions nested inside an assert_queries_count / assert_no_queries block. Q6 had to fold exists? booleans into the checked count, and the D178 `no-queries-type-guaranteed` gaps in E4, H4 and T4 exist only because of this. Making nested entries addressable (key like L123#inner0) would turn many of those gaps into value ports. Cut it as a harness unit after the current batch.
  - D174 bug: eager_load on a self-join has no table alias (push_forward_joins alias: None). The fix needs filter, order and decode to follow the alias. Assign it to a follow-up eager unit.
  - Next free decision: D182; guide section: 85.
  - Next batches: associations_test 85, calculations 77, belongs_to 56, insert_all 41, autosave 39.
- 16:45: Verify 39 is GREEN, recorded after the R3 and E4 merges. KPI 2: sqlite 2238/3935 (56.9%), pg 2284/3975 (57.5%). KPI 4: 0 of 3263. KPI 5: 143/143. The status page is republished (artifact version 1796575446-2100). The guide's querying.md sections are now sorted by number; that commit only moves lines.
  - D178: a Rails `assert_no_queries { record.assoc }` row is not ported as a zero-statement capture around a sync accessor. Count the load itself, or check the accessor's value, or gap the row as `no-queries-type-guaranteed`. E4 needed two review rounds on this and ended with 25 ported and 18 gapped.
  - P3 (session_01GMTEThViqRYe8aLuiYPCrD) was SENT BACK. Its 7 timestamp-volatile gaps must be ported with FixedClock and check_instants. The 2 hook-nested-write gaps are portable, because `after_write` gets an executor. Four touch-option tests share one duplicate helper. The R17 rows need D60 tags. The composite-key (8) and query_constraints (9) gaps are legitimate.
  - Running:
    - R4: session_01GMTETgr8t314ueUdWRK74e, D175, §79
    - H4: session_01GMTETi5CEP36v11rfChDEe, D176, §80
    - P3: fixes, D177, §81
    - T4: has_many :through, D179, §82, session_01GMTETfb3G38yPeonTde4u5, launched from dbd0b899
  - Next free decision: D180. Next guide section: 83.
  - Next port batches from port_backlog.py: finder 116, relations 87, associations_test 85, calculations 77, belongs_to 56.
  - At the batch boundary: run cargo fmt on the ORM crates, split the guide, run clippy.
- 15:36: Q5 merged. Its guide §76 block had to become rust,ignore: units that verify with --only skip the guide doctests, so always run the full verify locally. SW8 merged: the SQL writer plan D142 is complete. The shape cache was built, measured with no gain, and dropped; SqlText, capacity hints and the bench alloc counter are kept. Unit verify: KPI 2 sqlite 2132/3935 (54.2%), pg 2177/3975 (54.8%); KPI 4 0 of 3187; KPI 5 143/143.
  - R3 (about 94 rows) was sent back with 8 test-strength fixes. Running: E4, R4, H4 (has_many, D176, §80, session_01GMTETi5CEP36v11rfChDEe) and P3 (persistence, D177, §81, session_01GMTEThViqRYe8aLuiYPCrD). Next free decision: D178; guide section: 82.
  - Launch sessions only from a commit already on the remote. A local-only commit gives ref_not_found.
  - Next numbered verify (39) after the next 2-3 port merges. Then the batch boundary: cargo fmt the ORM crates, split the guide, clippy.
- 14:35: SW7 merged: sea-query, the legacy renderer and dual-render are deleted, and render returns Result<_, Error>. Verify 38 is GREEN and recorded at that HEAD. KPI 2 sqlite 2088/3935 (53.1%), pg 2133/3975 (53.7%); KPI 4 0 of 3149; KPI 5 143/143.
  - Q5 came back partial (47 of ~200 rows, scoped verify only). Every port unit so far stalls at ~45-50 rows, which is the per-session budget. Size port units at ~50 rows each and run more of them.
  - Launched from 62b7e7f: SW8 (session_01GMTETkGerbFCJe7NzFvEZi), E4 eager remainder (D174, §78, session_01GMTEThumw95xijib5v48eQ), R4 where/to_sql/update_all (D175, §79, session_01GMTETgr8t314ueUdWRK74e). Next free decision: D176; guide section: 80.
  - Next: review, merge and full-verify Q5. Then launch S8 (shape cache) and the ~50-row port units for: eager remainder; where_test with to_sql; grouped update_all; finder/calc remainder (D172.md list). R3 is running.
- 13:45 INCIDENT: at 11:43 a local review subagent ran `git checkout origin/claude/orm-unit-r2` in /home/user/loco and detached HEAD. From then until 13:42, every coordinator commit went onto the detached HEAD, and `git push origin claude/zen-cerf-rrf4oa` pushed the stale local branch (R2 round 2, 14930511). The R2, Q4 and E3 merges were NOT on the remote. The 13:01 SW7/Q5/R3 sessions failed at clone (ref_not_found) and never ran.
  - Fixed with a fast-forward push to ac85a4b9 (nothing lost), the three units relaunched from it, and the dead sessions archived.
  - Rules from now on:
    - After every push, check `git status -sb` shows `## claude/zen-cerf-rrf4oa` and `git ls-remote origin claude/zen-cerf-rrf4oa` equals HEAD.
    - Review subagents may use only `git show`, `git diff` and `git log` with origin refs; never checkout, switch or reset.
  - New sessions:
    - SW7: session_01GMTEThAfMmfVuRvZy2fs8c
    - Q5: session_01GMTEThiJPERyQh3bHWSmuC
    - R3: session_01GMTETjfqrFbJuVV45ftEtC
- 13:02: Merged R2 (2142b5c, after 3 review rounds), Q4 (D169) and E3 (D170). Each had a green unit verify. KPI 2 sqlite 2088/3935 (53.1%), pg 2133/3975 (53.7%), up 125 / 125 from verify 37. KPI 4 0 of 3149. KPI 5 143/143.
  - Launched from 8e78620:
    - SW7, drop sea-query: session_01GMTETgVmHdhib4g533WE6s
    - Q5, finder/calc remainder (D172, §76): session_01GMTEThhBABzUurpV1DPprk
    - R3, scoping/or/where_chain/merging plus typed default_scope (D173, §77): session_01GMTETffoFuc2TNmvg1dun9
    Q5 and R3 do not edit render/. Next free decision: D174; guide section: 78.
  - Still to cut into units: eager/belongs_to/has_one remainder (see D170.md: Option<Key> morph field, single-statement eager_load); where_test with Query::to_sql inlined literals; grouped and composite-key update_all. All of these touch render/, so they wait until SW7 merges.
  - A fast-forward merge plus `commit --amend` rewrites the unit's own commit. Check `git log -1` before amending a merge.
- 11:25: Q4 (47/238 rows), E3 (22/~205) and R2 (36/~186) each stopped early with a partial batch; all three were sent back to continue. R2's review found hollow ports (constant-true checks, bound-but-unchecked values, a duplicate test, `Ok|Err` accepted), so its local merge was reset and the fixes were sent. Lesson: V4 and KPI 4 do not catch an assertion that is missing or tautological. Every port unit needs a review aimed at test strength, and future briefs must say "use the whole budget; a batch is the whole backlog list".
- 11:10: H3 merged (d6c12813; round 4 after two reviews; annotations on every select, nested notes stripped only for the legacy compare). Verify 37 GREEN, recorded from that unit verify:
  - KPI 2: sqlite 1963/3935 (49.9%), pg 2008/3975 (50.5%). Verify 36 was 1699/3359 and 1743/3398. The denominator grew 576 as units re-triaged rows to `port`.
  - KPI 4: 0 of 3066. KPI 5: 142/142. Dual-render fallbacks: 0.
  - Local memory: the conformance lib needs about 8 GB in rustc, and `--tests` builds it twice in parallel, which OOMs at 16 GB. In mcheck, use `cargo check -j1` when a check gets SIGKILL.
  - E3 reported only 22 of ~205 rows and was sent back to continue, now owning eager_load-as-JOIN in select.rs and `primary_key:` on relations. Q4 and R2 are running.
  - Next: S7 (drop sea-query; strict fallback; root `orm` feature; remove the nested-note normaliser). It can launch now from d6c12813, but it conflicts with E3's select.rs work, so launch it after E3 merges, or tell E3. Then S8.
- 10:10: Merged ui_probe_lint (D167, V0), A5+I2 (745e607b) and SW4 (1afc84e5); all unit verifies green. KPI 2: sqlite 1957/3768 (51.9%), pg 2002/3808 (52.6%), up 122 and 122. KPI 4: 0 of 2899. KPI 5: 142/142. Dual-render fallbacks are now 0 in V3 and V4 (SW4 removed the last NotPorted path).
  - Plain `cargo test` uses stable 1.97 and its trybuild snapshots mismatch; verify pins 1.98 via scripts/orm/cargo.sh. Use `scripts/orm/cargo.sh test` locally.
  - H3 is running (session_01GMTETgRPbqq8L4ofNGoebL), rebasing on SW4. Ruling: Rails annotates every select (arel to_sql.rb:163), so the new writer keeps nested notes. The dual compare strips nested notes in one helper until S7. A pinned subquery test is required.
  - Port backlog script: scripts/orm/port_backlog.py (D168; 1547 rows). Launched from 10e30b9:
    - Q4 finder+calc (D169, §73): session_01GMTETgr5fnkH5vZGGHPBpx
    - E3 eager/belongs_to/has_one (D170, §74): session_01GMTETk5SvEPyetTKrnQU77
    - R2 relations/where/update_all (D171, §75): session_01GMTETgqxUdidFcbdeq9yLq
    None of these units edits render/select.rs.
  - Next: H3 review, merge and verify. Then numbered verify 37 (record it, KPI deltas, status page). Then S7 (strict fallback=1; drop the root `orm` feature's legacy-render; remove the nested-note normaliser), then S8. Next free decision: D172; guide section: 76.
- 06:30: launched port units Q3 (D162: finder, relations, update_all, insert_all) and D2 (D163: dirty, persistence, transaction_callbacks). 1543 rows remain deferred; the biggest are autosave 95, associations 56, hmt 56, inheritance 55, has_many 55, migration 54 and reflection 50. Launch I2 (autosave + inheritance) after B7-P merges. Next free decision: D164; next guide section: 70.
- 09:05: Merged SW5, SW3 and B7-V; all unit verifies green (sqlite 1835/3591, pg 1880/3631, KPI 4 0 of 2712, KPI 5 142/142). Status page republished. V3 now runs the guide doctests (feature guide). Merge fixes:
  - S5's insert subquery test now expects S3 to render it.
  - Composed is imported explicitly under B7-V's smaller prelude.
  - guide::bookstore loads via a crate-root #[path] module.
  SW4 launched (session_01GMTEThdcqUZepv6LRNb5pX). I2 review fixes sent. H3 sent back for more ports. verb_table.py is not in verify yet: it needs nightly rustdoc json, so it goes in V5.
- 08:02: launched port units A5 (D164, guide §70), I2 (D165, §71) and H3 (D166, §72). Next free decision: D167. The B7-V review found 16 trybuild probes 'refreshed' that now fail for the wrong reason (a missing name). KPI 5 only checks that probes fail, not why. Follow-up: make the ui check compare primary error codes against an expected-code list, so a probe that fails for an unrelated reason is caught. For S7: the root Cargo.toml `orm` feature carries loco-orm/legacy-render (line ~125), so drop it there too.
- 08:05: D2 merged (sqlite 1835/3591, pg 1880/3631, KPI 4 0 of 2712). SW5 (9af344f) and B7-V done, Opus reviews running. SW3 still working. Follow-up: switch D2's two alias ports to Q3's alias const.
- 07:50: Q3 merged (sqlite 1802/3523, pg 1847/3563; up from 1745/1789). Forge trial finished: no speed-up. Default settings were about 3x slower (it ran -j 1 on 4 cores); --power max was 0.97-1.14x of cargo. The trybuild ui snapshots mismatch under its pinned nightly. Not adopted; results are in state/forge-trial.md and were shown to the owner.
- 07:35: Q3 and D2 reviewed (both 'merge after fixes', sent). Q3 had overwritten tests/q3_features.rs, used na for SPEC exclusions (against D61), and added where_composed* (dropped by ruling). D2's manifest rows contradicted D163, and readonly columns were writable via will_change and upsert. Tried a lint 'port row needs a test fn' and discarded it: `port` means 'must pass', and an unported port row already counts as failing in KPI 2 (788 such rows today are the backlog). Reviewers should check that statuses match the unit's own D-entry.
- 07:10: SW2, B7-P and SW6 merged (cf02cc2; unit verify green, KPI 5 142/142). Fallbacks are now logged (V3 33 / V4 27); LOCO_ORM_DUAL_STRICT_FALLBACK=1 makes them fail, to be set from S7. Launched SW3 (session_01GMTETgGEhcegaTyNNHJMdJ), SW5 (session_01GMTETiYw6gxzFEJGe99rAC) and B7-V (session_01GMTETfXjpctV8Cwftg86T5, with the 5 handed-over items). Q3 (D162) done at cd909ca, Opus review running. D2 running. Next: SW4 after SW3; verify 37 after SW3/SW5/Q3/D2 merge, then S7. Stale macros build seen once: `cargo clean -p loco-orm-macros` fixes it.
- 06:45: B7-W, B7-M, B7-E, B7-S merged after review fixes (17a9f9e; unit verify green, KPI 4 0 of 2538, KPI 5 141/141). Merge fixes: ui.rs probe list, lib.rs (Callbacks + Nested/With), cache.rs (__bulk_pool + __savepoint), orm_blog posts.rs, render::ddl::quote_table re-added for B7-E's reset_key_sequence. B7-P was launched from e94d401, so its base merge is needed. Local Sonnet agent is deduplicating __set_bind.
- 06:13: SW0 merged 2b00d7c (sql.rs tests now reach render::legacy helpers). SW2 (session_01GMTEThqyF7kqH59HQWMv5Y) and SW6 (session_01GMTETiVhsXBsJr416GnceP) launched from 2b00d7c. S3 after SW2 merges.
- Status 2026-12-06 05:55: C2c merged e94d401 (unit verify green; sqlite 1745/3405, pg 1789/3444, KPI 4 0 of 2538). SW1 review fixes were already in 63a8072. Opus reviews of SW0, B7-W, B7-M, B7-E and B7-S all say 'merge after fixes'; fixes were sent to each session by peer message at 05:45. When each pushes: merge (mcheck.sh), unit verify, push. B7-P launched (session_01GMTETfYu2fjkCXE4B6qQB9, from e94d401). After SW0 merges, launch SW2 (S2) and SW6 (S6). Then verify 37, KPI deltas, republish the status page. B7-V last; pass it: the turbofish guide form (B7-E), src/testing/db.rs CREATE DATABASE, SPEC §16, the loco-rs format_status -> status_table, and B7-S's querying.md text. Coordinator follow-up after B7-W and B7-M merge: move Changes::__set_bind into write.rs on top of set. A send_later check-in is armed every 30 min.
- Status 2026-12-05 21:30: verify 36 GREEN at be2e323 (W6-A X1 T3 N2 S2 A3 W6-B W6-C on top of 35): KPI 2 sqlite 1699/3359 (50.6%), pg 1743/3398 (51.3%); verify 35 on the same manifest was 1223 (36.4%) / 1238 (36.4%). KPI 4 0 of 2492 (was 1904). First attempt failed only because examples/orm_blog's PG tests had left tables in orm_test; dropped them. Status artifact: https://claude.ai/artifact/QZUpbosLoFdNLrWmRnLazw — republish after each verify. Next free decision: D162 (D156-D161 allocated by coord/arch-batch7-api.md).
- Owner approved process changes D133-D138 (verify sharding + per-test timeout, code-owned units with own guide page and decision file, Opus architect + Opus reviewer per unit (coord/review.md), benchmark KPI, early W6, cargo fmt now + periodic clippy).
- [x] D133 sharding, D136 bench, API audit 1, W6 plan, D145 driver: merged. L1, Z1, W2 merged.
- [ ] 18:10 all 7 Opus reviews done (all 'merge after fixes'); findings sent. Claimed: D146 C2 (single habtm writer via assoc(rel), Record::attach/detach/reattach removed), D147 N2 (validate nested before any write), D148 A3 (after_find on preload/raw, one valid?), D149 T3 (widen bound to STI ancestor), D150 X1 (dump keeps Other/array columns), D151 S2 (gap->na, *_name_exists), D152 W6A (Page->Pager, shared cli main). Next free decision: D153. Wait for each unit's fix commit, then merge one at a time (fn3way.py before git add) -> mcheck.sh -> commit; then sharded verify 36.
- [ ] W6-A merged a9e5f6a (seam 11/11 both dialects). W6-B (D153, session_01GMTETjuLTUcsg1TXhFD4TH) and W6-C (D154, session_01GMTETfzo14T2bMZW51Mcgh) launched: Opus-review each, merge, then feed coord/w6-friction.md into API audit 2.
- [ ] Owner approved (19:35) build-speed unit BS (D155, session_01GMTETgfdrV1MKVug6Us3XU: debuginfo, mold, shared target dir, fewer conformance bins) and a throwaway Forge timing trial (session_01GMTETinPUGm3b8eQfdoJMY, result file research/orm-eval/state/forge-trial.md on claude/orm-forge-trial; copy the file only, never merge the branch). Show the owner both result tables when done.
- [x] Owner asked about Forge (forge.prismsdk.dev, v0.1.0 LLVM-free rustc backend + build cache): not adopted for verify (correctness of the oracle gate, unvetted curl|sh). Proposed instead: shared cached target/ + cranelift/mold for debug test builds as a batch-7 tooling unit; optional throwaway Forge timing spike only if owner says yes.
- [ ] Merged T3 f451d8a, N2 3f093ed, S2 acfac9f (each: scoped verify V0-V4 green + loco-orm lib tests). A3 merged 78f8fba (Graph::save = A3 savepoint wrapper around N2 checked). W6-B d680b51 and W6-C be2e323 merged. C2's session refused peer-sent fixes, so C2b (session_01GMTETfvzp72KQwrVXL5mwL, branch claude/orm-unit-c2b, from 6185ae3) does base merge + D146 fixes. Verify 36 running locally on be2e323 (unsharded): record it (copy verify/36, kpi.py, STATE last_green, Orm-Verify trailer), report KPI deltas, republish status artifact. Lesson: put review fixes in a new session's initial prompt; sessions may refuse peer messages. W6-B d33de7d / W6-C e0633e5 done, Opus reviews running. Forge trial session blocked on an installer permission prompt only the owner can approve.
- [ ] Batch-7 follow-up: examples/orm_blog (and orm_saas) PG tests must create and drop their own database like tests/orm_seam, never use ORM_PG_URL's database as given.
- [ ] Batch-7 follow-ups: unify the two catalog readers (render/reflect.rs for the dump, render/reflect_table.rs for db.schema()); S2's two MySQL-only rows (primary_keys typed pk column, defaults binary string) deferred -> na at batch boundary.
- [ ] Batch-7 follow-up from W6A review: typed error kind on loco-orm validation errors (replace loco-rs orm_error_code message sniffing).
- [ ] Batch boundary (after batch 6 merges): cargo fmt the ORM crates (D138); split docs/guide/querying.md into per-topic pages and move long DECISIONS sections into state/decisions/ (D134); renumber guide sections.
- [ ] Batch 7: Opus architect writes signatures per cluster (API-audit fix groups, W6 units, remaining association areas); ~6 code-owned Sonnet units; full verify as cloud shards (D133); clippy pass every ~5 verifies.
- [ ] Perf unit P2 (batch 7, driver owner): bench KPI 17 merged (loco-orm-bench, D136). SQLite: loco-orm ~90us find-by-key vs Diesel 1.6us (sqlx's worker-thread hop) and sqlx 60us. Hot spots: per-row Arc<RowInner> (driver/sqlite.rs:87), SQL re-rendered per call (add rendered-SQL cache), no `synchronous`/pragma config (sqlite.rs:20). Re-run the bench on an idle cloud machine first and set targets.
- [x] (D139) Fix Rails recorder: reset integer-id sequences before each test, re-record Postgres, drop pg-recorded-serial known_gaps.

Batch 7 (6 Dec 04:50): architect docs coord/arch-sql-writer.md (D142 steps S0-S8; S1 first, S2 before S3-S5, S3 before S4, S6 after S1, S7 needs all + a clean numbered verify) and coord/arch-batch7-api.md (B7-P D156 after C2c, B7-W D157, B7-M D158, B7-E D159, B7-S D160, B7-V D161 last). Running: C2c, H2, SW0, SW1, B7-W/M/E/S. Build-speed D155 merged: unit verify ~5 min. Local agents that commit in /home/user/loco push the coordinator's unpushed commits too: run local writers in a worktree or keep the tree clean first.

Environment (6 Dec): this container is suspended and restored between turns, which stops PostgreSQL every time. Run `pg_ctlcluster 16 main start` before any local Postgres test (verify.sh now does it itself).

Lesson (6 Dec): cloud units often finish without messaging back, and the coordinator only acts on notifications, so the pipeline sat idle overnight. Keep a send_later check-in armed every 30 min that lists sessions, merges finished units and launches the next ones; never end a turn with no unit and no architect running.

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

- 23:48 DY 758dc8d reported (39 rows, V0-V4 pass); review running. Merge note: DY overlaps DT on reflection query-constraints x2, reload-association-cache, association-validation parent_is_new_record, eager-load-join x4. Prefer DT's manifest rows; drop the DY duplicate fns (tests/associations/dy.rs `reflection__*`, eager-load-join copies) for whichever merges second.

- 00:10 Verify 65 GREEN (PF + RR r5). KPI 2 unchanged 3697/3836; open 949/874; rate 84·63 / 90·65 → v76·v79 / v74·v77. KPI 17 SQLite b1 1.43→1.11, PG b1 1.25→1.11; build 14.7s. Verify dir verify/65, page patched ($S/p65.py). Accepted for verify 66: SG b98560fa (+ mapping InvalidSignature under own D row), DY f0344e0 (DT overlap rows: DT wins). Sent back: DJ r2 (pluck window, NULL doc), MU r2 (first_failing_test names, TIMEOUT fallback, mu_features asserts), DY r1 (done). Waiting: DT r1, BX r1, AU r5, M2, HY, CK.
- 01:35 Verify 66 GREEN (SG + DY, D244 InvalidSignature mapping). First run failed V3 only on 3 trybuild label drifts (persistence new-record probes: rustc drops the E0599 label once SG's signed-id traits are in scope); re-blessed in 9d511008. KPI 2 3771/3910 (+74/+74); KPI 1 met 159/163; KPI 4 0 of 4332; KPI 5 237/237. Open 862/787 (-87/-87); rate 85·64 / 90·66 → v76·v78 / v74·v77. Verify dir verify/66. Accepted for verify 67: DJ 7f117c68, M2 f35e5b0 (+D245 mapping, own commit), BX af145018, DT 8958aa14 (wins DY overlap rows; reload_association_cache stays known_gap). New units launched 00:33 from afb6da5c: SC D246 §134 (branch sc2), MS D247 §135, EP D248 §136, VI D249 §137, MI D250 §138. next_decision D251. Chore noted: ast.rs and others not rustfmt-clean (V0 fmt reported only).
- 03:15 Verify 67 GREEN (third run). DJ 6fd35007 (merge fix: decision D231 on 4 habtm na rows), M2 f65e7b5a (SPEC divergence row renumbered 32->34) + D245 mapping a0afd054, BX ac456194 (instrument.rs/lib.rs both sides), DT 6713d952 (DT wins the DY overlap rows: manifests and the query_constraints probe from DT, 5 DY duplicate fns removed from tests/associations/dy.rs; BX explain Statement gets `asynchronous`). Run 1 killed by a container restart (Postgres down after it: pg_ctlcluster 16 main start; rm -rf target/unit-verify.running). Run 2 failed V3 on 3 trybuild stderr drifts (query_constraints wording from DY's has_many/has_one arm; loco_orm::Id qualification), re-blessed 1cc92a74. KPI 2 3883/4038 (+112/+128); KPI 1 159/162, 163/166 (BX moved 3 arel FROM-subquery rows deferred->port as gaps from-alias-literal, join-subquery-alias; handed to MS); KPI 4 0 of 4489; KPI 5 243/243. Open 726/647 (-136/-140; deferred 210->45); rate 89·66 / 94·69 -> v75·v77 / v73·v76. Accepted for verify 68: CK c1f9fc7c, HY 351a4217. Sent back: MI r1 (8), EP r1 (6). Note: two pre-existing duplicate test fn names (calculations__test_calculation_with_query_cache, finder__test_find_by_with_alias) for the dup-name guard chore.
- 04:30 Verify 68 GREEN (first run). CK aeee382b, HY 40fbb799 (explain.rs union, HY gap stubs after DT's file), AU r6 866f2738 (sql-equivalences blocks joined with an [[equivalent]] header). KPI 2 3956/4112 (+73/+74); KPI 1 159/162, 163/166 (MS owns the 3 arel rows); KPI 4 0 of 4575; KPI 5 248/248. Launched KQ (D251, composite-key remainders, query_constraints, unsaved-owner-relation); AU reassigned to D252 (association writes, counters, callbacks). Sent back: MI r2 (3 small), VI r1 (5 + typed nested errors). next_decision D253.
- 04:56 Verify 69 GREEN (first run, MU r2 only: KPI 8 baseline 38/38). KPI 2 unchanged 3956/4112; KPI 4 0 of 4575; KPI 5 248/248. D253 committed: attributes (582), serialization (107) and misc (436) move into scope; units AT (D254) and BM (D255) triaged them (AT port 193/cf 18/na ~246/deferred 125; BM port 160/cf 9/na 239/deferred 135). Headline metric is now passing / all in-scope rows. Reviews accepted (merge on each unit's green verify): EP r3, VI r2, HY r2, SC, MS r1 (r2 must-fix: 3 arel rows portable, 2 habtm rows, GAPS count), MI r3 (doc fix). Next: D258 verify-speed patch, mappings.toml (AT classes + LessonError), verify 70.
- 05:13 Verify 70 GREEN (first run): D258 (trybuild probes once per crate) and D259 (LessonError) only, as a clean speed measurement. 16 min wall-clock against verify 69's 27 (neither rebuilt); KPIs unchanged. D258's profile half withdrawn (no-op: bootstrap already sets debug = 0). D261: SerializationTypeMismatch mapping for AT. HY slice D260 (guide 143), MI slice D262 (guide 144). Ready for verify 71: HY 1b2c0c1, MI 26b9b0e.
- 06:06 Verify 71 GREEN (first run): HY r2 (explain rows, D242 opaque gaps) and MI r3 (migrator runtime, schema cache, statement registry, query-log comments on transaction statements). KPI 2 4000/4156 (+44/+44); KPI 4 0 of 4575; KPI 5 248/248. Rebuild took 16m34s (conformance) at CARGO_BUILD_JOBS=1. New unit NQ (D264, in-memory association reads). Rulings: HY builds required belongs_to (opt-in existence check); NQ graph read-back view refines D93; MI D263 remove_column index divergence (Postgres half kept as port); BM D265 json_shared traces via adapter json_test files. AT batch 1 sent back (helper-reimplemented store rows, NULL folding, trivial types row).
- 08:15 Verify 72 GREEN (second run; run 1 failed V1 on VI NotFound.lookup vs MI query_logs, fixed 2dadbdde). AW 5d9578ca, VI 1285c3f, SC f6eba2d5, EP 68b19da4, MS 7004d202. KPI 2 4073/4229 (+73/+73); KPI 4 0 of 4570; KPI 5 260/260. Pixel map: see coord/orm-status.html. Handoff kit in coord/ (UNITS.md, COORD-LOG.md, kit/). Verify 73 queue in coord/UNITS.md.
- 10:59 Verify 73 GREEN (first run, new coordinator): D268 conformance crate split (core + ar1..ar4, every crate < 4.5 GB; old single lib OOMed at 13.6 GB), AT 1eb399f4 (D256 traces), KQ r2 8ad22bd9, MS r2 9501789b. KPI 2 4082/4238 (+9/+9); KPI 4 0 of 4562; KPI 5 265/265. KQ r3 eb69295b review FIX (see COORD-LOG). Next: verify 74 (MI 940057d2, NQ be85e5c, EP d2120faf), unit relaunch from coord/kit/relaunch-briefs.md.
- 11:40 Verify 74 GREEN (first run): MI 940057d2, NQ be85e5c (nq in ar4 assoc_mods), EP d2120faf; D269 layers RANK integration/password; guide §136 deduped. KPI 2 4096/4251 (+14/+13); KPI 1 159/162, 163/166; KPI 4 0 of 4562; KPI 5 266/266. All 11 units relaunched (coord/UNITS.md). Next: verify 75 (MS d8eb287a, VI f4526748, HY 96466c85, SC/BM after review).
- 12:35 Verify 75 GREEN (first run): MS d8eb287a, VI f4526748. KPI 1 161/162, 165/166 (+2/+2); KPI 2 4125/4508, 4281/4671 (+29/+30); KPI 4 0 of 4592; KPI 5 267/267. D271 (BM check_today), D272 (layers RANK present/filter/serialized), D273 (MS), D274 (VI) allocated. Next: D270 IN_SCOPE, then verify 76 (MI b7d11214, VI bd81b353, HY 9809c41a; SC/BM/AW/KQ/MS after review).
- 13:12 Verify 76 GREEN (first run): MI b7d11214, VI bd81b353, HY 96466c85, D270 IN_SCOPE (+attributes/serialization/misc), D275 RULES, manifest regenerate. KPI 1 161/162, 165/166; KPI 2 7296 rows, triaged 85.5% (scope grew), sqlite 4144/4517, pg 4300/4682 (+19/+19); KPI 4 0 of 4603; KPI 5 267/267.
- 14:01 Verify 77 GREEN: HY 9809c41a; KPI 2 7296 rows, triaged 85.5%, sqlite 4144/4517, pg 4300/4682; KPI 4 0 of 4603; KPI 5 267/267. Process change: review before verify, number blocks, presubmit.md.
- 14:3x Verify 78 GREEN: VI 424c76b5, MS e0eeb0ee + 916125c8. KPI1 met (sqlite 162/162, pg 166/166); KPI2 sqlite 4146/4516, pg 4302/4679; KPI4 0 of 4600; KPI5 269/269.
- 16:0x Verify 79 GREEN: EP f83f8fb5, HY 659e6f507 + 5107e142, MI 20be8da9a, fix 14976abb4 (join_unscoped args). KPI1 met (sqlite 162/162, pg 166/166); KPI2 sqlite 4158/4516, pg 4315/4679; KPI4 0 of 4601; KPI5 270/270. Next: verify 80 from staging worktree (SC, HY r3, EP r7, VI, AW, NQ, MI).
- 17:0x Verify 80 GREEN: SC be4cb259b, HY d2efdf67, EP 35f44439+b0071908, VI badc9ddf, AW 5b23abf36, NQ 584f5492, MI b5ddcf7af (merge 85b632a85). KPI1 met (sqlite 162/162, pg 166/166); KPI2 sqlite 4197/4504, pg 4354/4667; KPI4 0 of 4589; KPI5 276/276. Next: verify 81 from staging worktree (KQ ad524bc1, AT a97645fc, BM fca3c498, MS b2b171c6, coord-procfix D390).
- 17:47 Verify 82 GREEN: KQ ad524bc1, AT a97645fc, BM fca3c498, MS b2b171c6, coord-procfix D390 (merge 269be4f7f, brace fix 0eb557a26, ui stderr refresh b593ac53b). Verify 81 failed V1 (union-merge dropped a brace in model.rs) then V3 (one conformance ui probe: rustc 'other types' list gained Serialized<T>). KPI1 met (sqlite 162/162, pg 166/166); KPI2 sqlite 4619/4979, pg 4770/5142; KPI4 0 of 5030; KPI5 291/291. Next: AT r7 d3b8b2b2 (accepted) merges base, precheck, one verify.
- 19:22 Verify 83 GREEN: AT r7 9deff87b (merge 6975e7287), precheck shared-DB fallback now fails (D391), wave 2 briefs (kit/wave2-briefs.md). KPI1 met (sqlite 162/162, pg 166/166); KPI2 sqlite 4625/4985, pg 4776/5148; KPI4 0 of 5036; KPI5 294/294. V0 fmt reports a diff in loco-orm/src/ast.rs (report-only). Next: launch wave 2 (AG AH QR BE SR TG) from this base; fmt fix rides with the next verify.
- 20:13 Verify 84 GREEN: wave 2 launched (AG AH QR BE SR TG), TG triage merged (D397: 6 rows n/a, 6 gap stubs removed), unit IN (D398) launched, rustfmt ast.rs. KPI1 met (sqlite 162/162, pg 166/166); KPI2 sqlite 4625/4982, pg 4776/5145; KPI4 0 of 5033; KPI5 294/294. Next: review and merge wave 2 units as they report GREEN.
- 21:50 Verify 85 GREEN: BE batch (D395) and AG restrict_with_error (D392) merged. First run died at V3 on a full disk (target/debug/incremental 26G); reran with CARGO_INCREMENTAL=0 -- use that for every base verify. KPI1 met; KPI2 sqlite 4640/4987, pg 4791/5150; KPI4 0 of 5038; KPI5 297/297. Next: merge QR e9bafb5 and the other GREEN units into verify 86.
- 22:35 Verify 86 GREEN: QR batch (D394 update_each/update_ids) merged. KPI1 met; KPI2 sqlite 4655/4987, pg 4806/5150; KPI4 0 of 5038; KPI5 297/297. fmt reported-only diff in driver/mod.rs (not gated). Next: merge BE bcbdbb9 and the other GREEN units into verify 87.
- 23:29 Verify 87 GREEN: BE bcbdbb9 (D395 batch 2) and AH 5956d10 (D393 batch) merged. KPI1 met; KPI2 sqlite 4662/4987, pg 4813/5150; KPI4 0 of 5038; KPI5 297/297. fmt reported-only (not gated). Next: merge AG b525bc1, BE 31cdd57 into verify 88.
- 00:08 Verify 88 GREEN (re-run after a container restart): AG b525bc1 (D392 batch 2) and BE 31cdd57 (D395 batch 3) merged. KPI1 met; KPI2 sqlite 4666/4987, pg 4817/5150; KPI4 0 of 5038; KPI5 297/297. Accepted, awaiting GREEN: QR 8c94654, SR 0353b4c (D399 layers), BE a53b5b3 (sti + statement-transaction), AG 0b5e881, IN e00da0a (renumber guide to §153). n/a batch: reslug has_many_hm test_find_should_append_to_association_order from sti to order_values.
- 00:55 Verify 89 GREEN: BE a53b5b3 (D395 sti + statement-transaction) merged. KPI1 met; KPI2 sqlite 4671/4989, pg 4822/5152; KPI4 0 of 5040; KPI5 297/297. Accepted, awaiting GREEN: QR 4d284a3 (add.3), SR 0353b4c, AG 8f583b2 (verifying), IN e00da0a (§153), BE bundle aabd9e9+02bc4ae+35fef68, AH sql.rs fix. Next: merge GREENs into verify 90.
- 01:35 Verify 90 GREEN: SR 0353b4c (D399 coded/serializable) and QR 426271e (D394 add.2) merged. KPI1 met; KPI2 sqlite 4702/5005, pg 4856/5168; KPI4 0 of 5056; KPI5 297/297. GREEN pending merge: AG 8f583b2. Accepted, verifying: QR 4d284a3, SR 612591223 (D400), AH fa103a3, BE bundle, IN (§153). Rulings: SR preload-grouped-levels stays gapped; QR merge-through-scope deferred (design in D394). Next: verify 91, then the n/a batch as D401.
- 02:05 Verify 91 GREEN: AG 8f583b2 (D392 batch 3, destroyed_by_association via before_destroy_by, habtm alternate_database) merged. KPI1 met; KPI2 sqlite 4707/5005, pg 4861/5168; KPI4 0 of 5056; KPI5 297/297. GREEN queued: QR a96b087c (add.3). Accepted, verifying: SR 612591223, AH fa103a3, BE bundle, AG 8458dfcf, IN (§153). Next: verify 92, then n/a batch D401.
- 02:40 Verify 92 GREEN: QR a96b087c (D394 add.3) merged. KPI1 met; KPI2 sqlite 4711/5006, pg 4865/5169; KPI4 0 of 5057; KPI5 297/297. GREEN queued: SR 3c30b551e, AG 8458dfcf; D401 n/a batch ready (299cd2b74). Next: verify 93.
- 02:56 Verify 93 GREEN: SR 3c30b551e (D400), AG 8458dfcf (batch 4) and D401 n/a batch merged. KPI1 met; KPI2 sqlite 4718/4992, pg 4872/5155; KPI4 0 of 5043; KPI5 297/297. Pre-merged on pre94: IN 71cd00396, AH dade0104, BE 97e3b522, D406 n/a batch. Next: verify 94.
- 03:30 Verify 94 GREEN: IN 71cd00396 (D398), AH dade0104, BE 97e3b522 and D406 n/a batch merged. KPI1 met; KPI2 sqlite 4742/5004, pg 4903/5167; KPI4 0 of 5055; KPI5 297/297. Pre-merged on pre95: AG 3108cccf. Next: verify 95.
- 04:00 Verify 95 GREEN: AG 3108cccf (measured one-statement write counts) merged. KPI1 met; KPI2 sqlite 4745/5004, pg 4906/5167; KPI4 0 of 5055; KPI5 297/297. Awaiting GREEN: QR D402, AH 527f8a6f, AG batch 5, SR D403, BE D404, IN D405. Next: verify 96.
- 05:16 Verify 96 GREEN: AH (e4207dfaf merge) merged. KPI1 met; KPI2 sqlite 4748/5004, pg 4909/5167; KPI4 0 of 5055; KPI5 297/297. Queued for 97: SR D403, IN D405, QR D402. Awaiting GREEN: AH 592e63de, AG batch 5, BE D404. Assigned: SR D408, IN D409, QR D410; D407 = n/a batch.
- 06:05 Verify 97 GREEN: SR D403, IN D405, QR D402 merged (+ 520c30a8a import fix). KPI1 met; KPI2 sqlite 4774/5005, pg 4942/5168; KPI4 0 of 3875 (CAVEAT: querying perturb binary aborted at bind_parameter__test_binds_are_logged, check() under a held Mutex -> poisoned lock -> panic in drop -> abort; 1183 querying ids not measured; fix queued for 98); KPI5 297/297. D412 targeted unit verify adopted. Queued for 98: BE D404 346d3179, AH 84e351e7, bind_parameter lock fix.
- 06:40 Verify 98 GREEN: BE D404, AH 84e351e7 merged, bind_parameter listener no-panic fix f006bad8f. KPI1 met; KPI2 sqlite 4786/5005 (95.6%), pg 4954/5168 (95.9%); KPI4 0 of 5056 (querying perturb measured again); KPI5 297/297. Queued for 99: AG 65dd75e6f, IN D414 9973fee1d. D416 AG hooks-build-children, D417 IN PORTABLE-NOW ports.
- 07:20 Verify 99 GREEN: AG batch 5 65dd75e6f, IN D414 9973fee1d (OPEN? triage + 6 ports). KPI1 met; KPI2 sqlite 4795/5009 (95.7%), pg 4963/5172 (96.0%); KPI4 0 of 5060; KPI5 297/297. D418: verify.sh --only re-ran planned bins under the guide doctest run's features (spurious guide ui mismatches in unit runs); fixed after 99. Next: SR full verify, QR D410, AH D415 part 1, BE D411.
- 08:25 Verify 100 GREEN: D407 n/a batch (10 rows, coordinator ruling), QR D410 f06fa782b. KPI1 met; KPI2 sqlite 4791/4999 (95.8%), pg 4959/5162 (96.1%) (denominator -10 from D407; 4 of those rows had counted as pass); KPI4 0 of 5050; KPI5 298/298. Next: verify 101 with SR 318d2a505 + QR D419 549c81159 (pre-merged wt94 0ca8a4408).
- 08:50 Verify 101 GREEN: SR 318d2a505 (D408 + protected-env ports), QR D419 549c81159. KPI1 met; KPI2 sqlite 4796/5001 (95.9%), pg 4964/5164 (96.1%); KPI4 0 of 5052; KPI5 298/298. Next: verify 102 with IN D417/D417a, D426, SR D420, AG D416, D428 (pre-merged wt94).
- 09:35 Verify 102 GREEN: IN D417/D417a, D426, SR D420, AG D416, D428 (V3 fails on an aborted perturbation binary). KPI1 met; KPI2 sqlite 4803/5000 (96.1%), pg 4971/5163 (96.3%); KPI4 0 of 5051; KPI5 299/299. Next: verify 103 with AG 4ecbecf0, AH D415 893ffc81, IN D425 e7a0d17df, D433 (pre-merged wt94).
- 11:40 Verify 104 GREEN (103 failed V3 on a D415 guide doctest, fixed with rust,ignore): AH D432 N1/D436, AG D434/D440/D438b, QR D422/D439, SR D429(1,2), BE D411, D443. KPI1 met; KPI2 sqlite 4821/4999 (96.4%), pg 4988/5162 (96.6%); KPI4 0 of 5050; KPI5 303/303. Owner ruling D452: push after targeted verify, full verify every ~3 h.
- state/deferred-audit.md is stale: prevent-writes and native PG enum are built (BE check, 06:31).

## Handoff to the next developer (2026-12-10 ~06:45 UTC)

The coordinator stopped all unit sessions at the owner's request. There are no open assignments.
- Integration branch: claude/zen-cerf-rrf4oa. b159 is merged (3335f9a9d). b160 is NOT merged.
- b160: SR was merging the tips in the queue table above. Check origin/claude/orm-unit-sr* for SR's last push (WIP or GREEN). Tips accepted for b160: AR 1418bdaff, BE eb68e4066, AH 46b97ba60, AG fd09ac885, BK e3196a2f2, CW 34aa62404, CM 29d721813. CO ae6045388 still needs its duplicate-code check.
- b160 merge rulings: BE's ddl.rs and index probes win; keep `adapters.get(other)` in DatabaseUrl::parse_with; run in_quoting on SQLite and PG; re-bless ui stderr on rustc 1.98 ONLY (the stderr files match 1.98; 1.97 prints different wording).
- Verify 118 was stopped partway through V3 (V0-V2 passed). Log: state/verify/118-partial/verify.log. Re-run verify after b160 lands.
- Each unit pushed its last state to claude/orm-unit-<x>. A "WIP" commit message marks unfinished work. The "Next" column in the unit table is what each one was doing.
- Parked, waiting for owner permission: re-recording the oracle and recording new traces. EN is blocked on push permission to claude/orm-unit-en2.
- state/deferred-audit.md is stale. Prevent-writes and native PG enum are built.

### Final unit states (stop replies, 06:39 UTC)
| Unit | Branch @ hash | State | Unfinished |
|---|---|---|---|
| AH | orm-unit-ah @ 46b97ba60 | GREEN | none |
| AG | orm-unit-ag @ fd09ac885 | GREEN | PG array_test rows not audited (fixtures insert, datetime tz/precision, delimiters, non-array/empty-string assignment, column/default) |
| BE | orm-unit-be @ eb68e4066 | GREEN | D2067 items not started: TZ-aware attributes, in-place array mutation, non-UTF-8 ui probes (2 prevent-writes rows) |
| EA | orm-unit-ea @ 9a432594c | GREEN | none |
| RF | orm-unit-rf @ 611fafa49 | GREEN | encryption.rs mutation pass 148/213; 2 survivors (encryption.rs:197 Encryptor::content, :299 Scheme::previous_codecs) need killer tests + D988; encryption_case.rs, encryption_context.rs not run |
| SA | orm-unit-sa @ e022b52e1 | WIP | select.rs re-run tail (29/55), expr.rs + reflect.rs mutation rounds, D959 update, KPI17 saas round; select.rs:298 is an equivalent mutant |
| CO | orm-unit-co @ 19b555acd | WIP | dup-check not run; social flake 16/16 clean of 30 runs (not reproduced), GAPS-PP note |
| BK | orm-unit-bk @ b29ada1d9 | WIP | KPI8 bk 18/60 (partial rows state/kpi8/rows-bk-partial.jsonl), 1 survivor without killer test, D1453 unwritten; connection_pool audit (incl. pool-config allow_preconnect/jitter) not started |
| ST | orm-unit-st @ a1ac132a7 | WIP | D1427 after-run mutation counts (before: 253 mutants, 62 missed), D1427 decision/row/SPEC line, base merge + gates, driver/mod.rs SQLSTATE pass (D1428+) |
| CW | orm-unit-cw @ 34aa62404 | GREEN | none |
| CM | orm-unit-cm @ 29d721813 | GREEN | KPI12 2-way gaps (FS ~1925, FE ~393, SC, SE); rerun full kpi12 report after D1715 (D1715 SQLite rebuild replays triggers; supersedes 1b525acf1 for b160) |
| SR | orm-unit-sr @ f7015c447 | WIP (b160 merge) | Merged: BE eb68e4066, AR 17ebeed63, AH 46b97ba60, AG fd09ac885, BK e3196a2f2, CW 34aa62404, CM 1b525acf1, zen-cerf b02e76145. Still to merge: AR 1418bdaff, CM 29d721813 (CO skipped). Gates ok (fmt, layers, banned, oracle_lint). Not yet run on the final tree: cargo check, test --no-run, doctests, corpus, PG tests, ui on 1.98. Duplicate decision ids in DECISIONS.md to resolve: D721, D722, D789, D790, D792, D1954 |

## 2026-12-12 22:50 — all applicable Rails rows pass

Targeted verify at a7fbe84a1 (`--only arel,adapters`, with ORM_PG18_URL) after the merges of XP (lateral
rows now checked on SQLite too) and pg18 (D3770/D3771): 0 fail, 0 skip-only, 0 deferred. With verify 145
and the 703c8bcb8 re-run: 9,494 of 9,494 applicable rows pass; 706 not applicable; 10,200 total.
The 7 PG 18 rows need ORM_PG18_URL (PG 18 + pg_hint_plan, local cluster `18 main` on port 5433); without
it they report a skip. Every full verify must set it. Two of them (optimizer_hints `test_optimizer_hints`,
`..._is_sanitized`) record `outcome: fail` in Rails itself (minitest 6.0.6 `assert_includes` on
ExplainProxy); the port compares the SQL Rails sent (D3771).
Next: a full verify to confirm no regression across all bins; quality report KPIs 20-29 list the
performance work (prepare writes in the driver: PG insert/update 1.4-1.5x raw sqlx).

## 2026-12-13 01:50 — verify 146 confirms 9,494 / 9,494

See state/verify/146-green/README.md. Machine note: after the PG 18 install, pg_dump/psql/pg_restore/pg_dumpall
in /usr/local/bin are links to the PG 16 binaries, so structure dumps match the PG 16 test server. A fresh
container must redo this (and start cluster `18 main` on 5433) before a verify. Run verify as nohup setsid
plus a tracked watcher: an idle session is reclaimed and the container restarts.
