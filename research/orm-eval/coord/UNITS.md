# Live units: who is doing what (coordinator's board)

Updated at every numbered verify and every review ruling. If you are a new coordinator
taking over from another Claude account, this file plus `HANDOFF.md` §"Takeover" is
everything you need: the unit *sessions* below belong to the previous account and you
cannot message them, but every unit's work is on its pushed branch, and each row says
what is accepted, what is waiting on a fix, and what comes next.

Last update: 2026-12-08 12:35 UTC. Verify 75 GREEN (c0fd796d5, pushed). Verify 76 collecting.
All 11 units relaunched by the second coordinator from base 5ab5de5; their next steps are the
UNIT blocks in `kit/relaunch-briefs.md` (that file supersedes the "next" column below).

## Wave 3 (third coordinator, launched 2026-12-10 14:06 UTC from eb4004d06)

| Unit | Decision / guide § | Branch | Session | Brief |
|---|---|---|---|---|
| XA | D1832 / 514 | xa | session_01GMTEThR33se9c2Q7Kpo9Sa | rows with 0 checks on SQLite at v121 (29) |
| XB | D1833 / 515 | xb | session_01GMTETgBPyjJ2baU4Yinyju | deferred-feature audit, non-PG families |
| XC | D1834 / 516 | xc | session_01GMTETguBCUfFt75ommibWE | deferred-feature audit, PG families + prevent-writes |
| XD | D1835 / — | xd | session_01GMTETiJjKVrxH8ac7Dd1Kz | Rails-parity audit of past decisions; remove change_table remove_if_exists |
| XE | D1836 / — | xe | session_01GMTETip1hcYfiP6SsQxAaT | corpus differential sweep, apps analytics..messaging (SQLite + PG) |
| XF | D1837 / — | xf | session_01GMTETijY5BJv3P9mZfESDb | corpus differential sweep, apps museum..warehouse (SQLite + PG) |
| XG | D1838 / — | xg | session_01GMTETfY5Qb7xy4MWMk6Pd8 | Rails-parity audit of D800-D1699 |
| XH | D1840 / — | xh | session_01GMTETiyxyhLkXPVv1Kc94G | guide quality: duplicate sections, runnable fences, split querying.md |
| XI | D1841 / — | xi | session_01GMTETffg4wjdB18wzibMA6 | new corpus apps guild/estate/archive (associations) |
| XJ | D1842 / 517 | xj | session_01GMTETfq47mEscLphc3u93r | newcomer trial app from the guide only |

Reassigned 14:27: XE -> new corpus apps franchise/catalog/workflow; XF -> geodata/reporting/secrets; XC -> Rails-parity audit D1-D799 (D1839).
FIXED POOL: these ten sessions only; feed them from coord/QUEUE.md as they finish.

Each must merge claude/zen-cerf-rrf4oa once the coordinator sends "base pushed" (after verify 122).

## Merge queue (verify 75)

| # | What | SHA | Status |
|---|---|---|---|
| 1 | MS D247 r3 | `d8eb287a` | MERGED, verify 75 GREEN |
| 2 | VI D249/D266 | `f4526748` | MERGED, verify 75 GREEN |
| 3 | HY D260 | `96466c85` (-> `9809c41a` ACCEPT if its verify is green) | 96466c85 merged, in v76; 9809c41a GREEN (KPI4 0/4563) -> v77 |
| 4 | SC D246 | `a631fcb7`+ (342491a4 FIX applied; items a-d done, e next) | review after its full verify |
| 5 | BM D255 | `093132ad` | review FIX (authenticate_by short-circuit, 5 quoting R17 rows, date volatility, mixin/cache_key dropped checks, R09 rulings; fda286bb split waived) |
| 7 | VI D266 r2 | `bd81b353` (817058ff+nits) | merged, in v76 |
| 8 | MI D262 r3 | `b7d11214` | merged, in v76 |
| 9 | MI D262 r4 | `bb4869dfa` | review FIX: counter-touch-merge build, SillyReply, timestamp-second-pair port, split before-committed; gap row rewrite |
| 6 | AW D252 | `8aa6daf38` | review FIX (counter-cache-size, callback-writes, has-many-counter-live, after-commit-dedupe); sent back |

## Relaunched sessions (second coordinator's account)

| Unit | Branch | Session |
|---|---|---|
| AW | au | session_01KLubvedXmKN7dLLpmDHkYA |
| MI | mi | session_01KLubvf9qRcqd6HBto1VMuo |
| NQ | nq | session_01KLubvivizkikRyr8KsKDN5 |
| MS | ms | session_01KLubvho5aKitHJ9c2Dogsu |
| AT | at | session_01KLubvggrVrfpCWip8zfAhL |
| BM | bm | session_01KLubvhNBsQ1PJ4pYcrxBSd |
| EP | ep | session_01KLubvfy159BnDoEf33quqm |
| KQ | kq | session_01KLubveboMDzC5qUngbArXQ |
| SC | sc2 | session_01KLubvfa2D9GZTGncoT29YD |
| HY | hy | session_01KLubvh2PzLeL9PrV5fXt9u |
| VI | vi | session_01KLubvfLdK5NvhsMqpbCRNK |
| AG (wave 2, D392) | ag | session_01KLubviAQEfD8YkpPgxSam5 |
| AH (wave 2, D393) | ah | session_01KLubveae8smBkPPZFGwnQV |
| QR (wave 2, D394) | qr | session_01KLubvj6sBT9ySys7t81QNJ |
| BE (wave 2, D395) | be | session_01KLubvgi6ua87NN1Hvh6FXm |
| SR (wave 2, D396) | sr | session_01KLubvhXELXjdPhAQRq72hQ |
| TG (wave 2, D397) | tg | session_01KLubvfy8GMfVXSn7fS9Npo |
| IN (wave 2, D398) | in | session_01KLubvgX58vJc7n3G6y2UB4 |

## Units

Branch = `claude/orm-unit-<x>` on origin. "Tip" = last SHA seen by the coordinator.

| Unit | Decision / guide § | Branch (tip) | State | What it must do next |
|---|---|---|---|---|
| **MI** migrator, STI, touch, write SQL | D250, D262, D263 / 144 | `mi` (`714d5471`) | handed in | after merge: rest of the D262 slice (STI 14, touch 10, sqlite/write 15, instr/qcache 7) |
| **KQ** composite keys, query_constraints | D251 / — | `kq` (`d6de5f96`, accepted `8ad22bd9`) | r2 green+ACCEPT, in queue | next round: query_constraints FK derivation at macro time, disable_joins draft test, SPEC §12 slugs, draft association setter |
| **MS** relation merge, select, derived tables | D247 / — | `ms` (`a0cdb3f1`) | r2 queued; **r3 FIX** | r3: build projection tuples 13–16 (do not edit SPEC §4.6 down to 12; note std traits stop at 12), check other "up to N" SPEC lines, confirm `check_sql` fails on an empty capture; nits |
| **EP** eager loading / preload | D248 / 136 | `ep` (`e5f6e3f3`; reviewed `fe9cc13d`) | **FIX** | (1) restore the 8-table scope (7-tuple Plus = 8-tuple, 8-tuple Plus = ScopeFull; ds_features `eight()`, ui `ds_ninth_join`); (2) validate nested eager specs (filter/order/pool, OWNER_SCOPED) — better: support filters on nested levels; (3) re-slug stale stub finder_fc.rs:380-388 + GAPS-PP rows. Then build nested table aliasing (Rails alias_tracker) → L1382, limiting_and_is_distinct |
| **HY** manifest hygiene, result objects, reflection, required belongs_to | D242, D260 / 143 | `hy` (`e6fb2d75`) | 0867b4da green; review **FIX** | 5 result_test rows na(R17)→na(R09) (cast_values is a Ruby Type protocol), add D260 DECISIONS row; D260.md design additions: graph-attached parent counts as present, standalone validate API with executor (no statement when keys unchanged), polymorphic foreign_type re-check, apply belongs_to scope in the existence SELECT, name the composite-nil row; then build `required`. Gap `skips_parent_presence_check_if_parent_has_not_changed` (Rails counts SAVEPOINT+UPDATE+RELEASE; loco one statement, SPEC §12.10) but assert "no SELECT" in a feature test. Nits: Pirate 19 relations, `Described::ser` model name, `RawQuery::columns` via prepare/describe, multi-column order test |
| **NQ** in-memory association reads | D264 / 145 | `nq` (`be85e5c7`) | review fixes in, own verify running | tests for `__targets` on Through/SetIds/BelongsBoth; transactions retry row (save_ref); 5 validation rows; inverse_of for `as=` and morph_to |
| **SC** default scopes, named scopes | D246 / 134 | `sc2` (`d94b0997`; merged `f6eba2d5` in v72) | building next round | fix default scope applied twice per read (load.rs `default_hop_scope` + Query::new), scope before FK, port default-scope-closure-state; then reflection-scope-proc 3, create-with 2(+2 nested), extension-override 2, relation-extending 1, association-extension-methods 1, where-clause-opaque 2, blank-args 1, none-to-sql 1; eager_load default-scope variant |
| **VI** validations → attributes API | D249, D266 / 146 | `vi` (`1155c692`; merged `1285c3f` in v72) | building | D266: date_time_precision + time_precision (10, `#[column(precision=n)]`), attributes API / virtual attributes in attributes_test (25). NOT filter_attributes / aggregations (AT owns) |
| **AW** association writes, counters, callbacks | D252 / — | `au` (`5d9578ca`, merged in v72) | next round | has_one_transaction gap reason, probe, LessonError check_err (mapping D259), callback-writes, counters |
| **AT** attributes area (582 rows) | D254, D256 (protected) / 141 | `at` (`c079b85f`, WIP; batch 1 `0bf46a3` reviewed) | batch 1 **FIX** | store helper rows → R09; serialized default-null: build or gap (no NULL folding); trivial types row deferred; enum fixture-date mask in oracle.rs; no `.is_ok()`; legacy null; mislabels; probe diagnostics. Owns filter_attributes + aggregations (built on ce5d3351) and the other deferred rows except VI's two areas. multiparameter → na(R03) ruled. Mapping D261 already in base |
| **BM** misc + serialization (543 rows) | D255, D265 / 142 | `bm` (`52cc733b`) | **FIX** | 24 quoting rows wrongly na(R15): port via `render::ddl::literal` / `to_sql_inline`, D row for any reclass; register all known_gap slugs in GAPS-PP; flip 78 batch-d rows deferred→port; has_secure_password → bcrypt cost 12, 72-byte max, verify cost ceiling, no short-circuit in authenticate_by, D row; split recorder commit fda286bb (oracle_common.rb + traces + TRACES.sha256 own commit, own D row = D267; oracle.rs separate). Then base_test (69) + serialization json_shared (17) |

next_decision: **D390** (coordinator; units use their blocks below; D279 given to SC: none() as query flag) (D278 given to VI: persistence known-gaps slice (lock-version-residual, timestamp-volatile, upsert-index-name/expr, insert-returning-expr, failed-save-state, persistence-key-update, schema-cache*); D276 VI marked-for-destruction port; D277 VI attribute-type-objects na(R09); D275 = manifest RULES inheritance_test -> persistence; D270 = IN_SCOPE done; D274 given to VI: i18n-generate-message-hook na(R14); D273 given to MS: check_sql empty-projection + bare qualifier folding; D272 = layers RANK present/filter/serialized) (D270 reserved: coordinator IN_SCOPE misc/serialization/attributes; D271 given to BM: oracle check_today).

## Scope picture (verify 71, fixed denominator 8,005 = D253)

Open, not passing, not na, by area: associations 280, migrations 173, querying 106,
arel 66, persistence 45, transactions 32, validations 24, callbacks 18; attributes 582,
misc 436, serialization 107 (AT/BM, still mostly untriaged in base). Out of scope:
adapters 1,780, encryption 219, fixtures 196.

## How a unit is launched (if you need a new one)

Brief template: `coord/kit/brief-example-nq.md` (the last unit launched). See also
`HANDOFF.md` §"Takeover". Units are Sonnet cloud sessions on this repo, revision = a FULL
SHA of the coordinator branch, outcome branch `claude/orm-unit-<x>`, told to read
`coord/remote-common.md`, `coord/unit-common.md`, `coord/UNIT-CHECKS.md`. Reviews use
`coord/kit/review-common.md` as the prompt preamble (read-only Sonnet reviewer in a
worktree).

## Wind-down hand-ins (2026-12-08, owner usage at 90%) — all 11 in, all units stopped

Every unit was told to stop at a stable state, push, and report. The next coordinator relaunches a unit from the tip below with the "next" text as its brief.

| Unit | Tip | State | Exact next step |
|---|---|---|---|
| AW | `au` @ `5d9578ca` (all merged in v72) | verify green | (1) merge coordinator branch (append conflicts only); (2) habtm_destroy_order L13/L56 in associations_aw.rs -> `check_err` (D259); (3) MUST-FIX has_one_g2 test_has_one_transaction gap reason (Account before_delete_in reads firm; port or correct reason in has_one_g2.rs, D252.md, GAPS-PP); (4) trybuild probe: write inside before_delete_in must not compile; aw_features asserts hook sees uncommitted rows; (5) callback-writes 3, has-many-counter-live 4, counter-cache-size 3, association-callbacks 5 (habtm L124-L186), after-commit-dedupe 4 |
| MI | `mi` @ `714d5471` (940057d2 green, v74 queue) | 2 commits past green unverified (uniqueness STI ports; SQLite pass, PG not run) | full verify on 714d5471; then sti-unscoped-block (Query::join_unscoped), touch-relation/touch-later-has-one/-belongs-to/touch-statement-count, prepared-statement-registry, in-list-bind-limit, timestamp-second-pair, before-committed-all-records, counter-touch-merge (one UPDATE for counter+stamp+lock), recorder-placeholder-options. sti-blank-discriminator stays a gap |
| NQ | `nq` @ `93ebdef` (be85e5c green, v74 queue) | tip adds feature tests only (sqlite+pg green), no full verify | (1) transactions retry row au_gaps.rs L396: `Graph::of(&book)` onto new author's graph, `tx.transaction(|sp| { graph.save_ref(sp)?; sp.set_rollback_only() })`, then `graph.save_ref(&tx)`, check `book.reload().related(author).first()`; (2) 5 validation rows (association presence/absence, never-saved draft); (3) inverse_of on as=/morph_to 5 rows (Relation::Inv); (4) relation-unloaded-sql 5, association-scope 4, association-scope-link 3, collection-proxy 3; (5) trybuild probes. Listed in D264.md |
| MS | `ms` @ `41ff05f6` (9501789b merged in v73) | r3 a0cdb3f1 RED: only 3 stale conformance ui .stderr (tuples 9-12) | (1) `python3 research/orm-eval/state/decisions/D247-r3fix.py` from repo root (recursive tuple macros to 16/8, SPEC 4.6, GAPS-PP, ms_features); (2) `cargo test -p loco-orm --test ms_features` sqlite+pg; (3) `TRYBUILD=overwrite` conformance (and loco-orm) `--test ui`, confirm only .stderr changed; (4) full verify, then review. Still gapped: arel join-subquery-alias |
| AT | `at` @ `44a072b` (= verified batch-1 0bf46a3 + 1 doc para) | batch-1 green (V0-V4, KPI4 0 of 4763) but review FIX list NOT applied | re-apply only test-side fixes from ce59607 (tests/at_*, manifest, src/oracle.rs, ui probes) onto 0bf46a3 (`git checkout ce59607 -- <path>`), verify; then re-add features one at a time (present.rs, composed assign, write/dirty.rs store per-key, filter.rs, serialized.rs NULL-as-default; notes D254-F1..F3, guide §141/142), macro additions opt-in. Keeps filter_attributes + aggregations; VI owns precision/attributes-API rows |
| BM | `bm` @ `cbb70c1` | misc 236 + serialization 41 green sqlite+pg; NO full verify, base 74ed2ef4 not merged | (1) merge coordinator branch, run full verify, then review; (2) coordinator: 6 quoting rows na(R17) need a SPEC §12 row or reclassify (booleans 1/0, backslash doubling, quote_string_no_column); add `misc`,`serialization` to scripts/orm/ormlib IN_SCOPE/UI_PREFIXES (protected: own commit + D row); oracle fixes oracle-volatile-rows (base__test_no_limit_offset), oracle-sequence-state (PG bulb id), quoted_date/type_cast_date volatile. See decisions/D255.md |

| EP | `ep` @ `d2120faf` | 431dcdba V3 red only on 13 stale conformance ui .stderr (re-recorded in d2120faf); not re-verified | full verify on d2120faf -> if green it replaces 431dcdba in the v74 queue. Then (all gapped in GAPS-PP): eager-load-nested-alias (alias_tracker-style alias in Include::eager_joins/push_forward_joins), morph-nested-preload 3, owner-scoped loader batching, preload-grouped-levels/ping-pong, preload-loaded-rows, through-table-condition, self-join rows, relation-unloaded-sql 5 |
| KQ | `kq` @ `eb69295b` (r2 8ad22bd9 in the unpushed v73) | r3 full verify GREEN (V0-V4, KPI4 0 of 4564, KPI5 254/254); review of r3 not done | review eb69295b (d6de5f96 FIX list: belongs_to-only PartialRow::set, query_constraints FK derivation, Rails wording); on ACCEPT add to the v73 redo / v74 queue in place of 8ad22bd9. Then composite-key-polymorphic x3 (start at load.rs morph_hop; needs `#[morph_to(.., id = (a, b))]`), unsaved-owner-relation x4, has-one-through-many, composite-key-key-change-cascade, relation-primary-key-through |
| SC | `sc2` @ `f32da115` | 83587b5d V3 red on 3 stale loco-orm snapshots (scope-first order), fixed in f32da115; loco-orm tests green sqlite+pg; NO full verify | full verify on f32da115, then review. Next: (a) reflection-scope-proc 3 -> na(R09) D246 in manifest/ar/associations/inverse_associations_test.toml (L118/L132/L146), delete 3 stubs in associations__inverse_associations.rs, close GAPS-PP row; (b) none-to-sql: Query::none keeps a renderable false term (ast.rs:228 fold, is_empty_set ast.rs:710), merge renders `WHERE (1=0) AND ..`; (c) blank-args `()` for order/group/reorder/reselect/unscope/references/includes/preload/eager_load/joins/left_joins/optimizer_hints; (d) default-scope-closure-state stays gapped; (e) create-with-nested-attributes 2, extension-override 2, relation-extending 1, association-extension-methods 1, where-clause-opaque 2 |
| HY | `hy` @ `7cac02e6` (= d386cd6a + merge of 5a8599a6) | review FIX applied, `required` belongs_to built; tests green sqlite+pg pre-merge; post-merge conformance build OOM (13.7 GB) so NOT run | after the memory fix: `ORM_DIALECT=sqlite|postgres scripts/orm/cargo.sh test -p loco-orm-conformance --test associations -- associations__belongs_to_required reflection__`, `cargo test -p loco-orm --test hy_required`, one full verify, review. Check GAPS-PP merge (result-object rows dropped: MI ported them). Not built: polymorphic `required` re-check |
| VI | `vi` @ `d7cba4b7` | review fixes (5dfe3959 list) applied; loco-orm vi tests green sqlite+pg; conformance binaries not re-run (OOM); no full verify ever passed | after the memory fix: `ORM_DIALECT=sqlite|postgres scripts/orm/cargo.sh test -p loco-orm-conformance --test vi_attributes --test vi_precision` (watch L183 attribute_names order), one full verify, review |

**Verify 73 is RED (OOM, not a code error) and its merges were NOT pushed.** v73 = this branch + `mergeone.sh` of 1eb399f4 (AT traces), 8ad22bd9 (KQ r2), 9501789b (MS r2). Both runs SIGKILLed rustc building the `loco-orm-conformance` lib in V3. Hand-resolved conflicts to redo: `associations_h3_gaps.rs` (drop the two through-preload stubs EP ported in associations_ep.rs and the 3 composite preload stubs KQ made na(R17); close the brace), `loco-orm/tests/ui.rs` probe list `"dj","dt","ck","vi","sc","ms","kq"`, `manifest/sql-equivalences.toml` (union both sides), GAPS-PP (union). **First job of the next coordinator: fix the conformance lib's peak memory (see Memory choke point), then redo v73 and add the v74 queue (MI 940057d2, NQ be85e5c, EP d2120faf once green).**

**Memory choke point (read first).** The `loco-orm-conformance` lib test-profile build peaks near the container's 16 GB, and even the pushed v72 base (5a8599a6) + HY hits 13.7 GB and is killed: v72 and v73 each had a first run SIGKILLed in V3 (rustc, no code error; rerun passes), and AT's macro additions pushed it to ~13.6 GB and OOM. Before adding per-model macro expansion, measure `/usr/bin/time -v cargo build -p loco-orm-conformance --lib`. Fix candidates: split `loco-orm-conformance/src/ar/**` into more crates or modules behind features, make heavy derive output opt-in, `codegen-units`/`debug=0` for that crate in the dev profile. A V3 SIGKILL = rerun once, then treat as red.

## Number blocks (from 2026-12-08 13:50; process change, see kit/presubmit.md)

Each unit takes D numbers and SPEC §12 rows only from its own block. The coordinator keeps D390 and up, and SPEC §12 rows 95 and up. Numbers given out before this table (D273 MS, D274/D276/D277/D278 VI, D279 SC none-flag, SPEC §12 row 35 BM, row 36 HY) stay with those units.

| unit | D block | SPEC §12 rows |
|---|---|---|
| AW | D280-D289 | 40-44 |
| MI | D290-D299 | 45-49 |
| NQ | D300-D309 | 50-54 |
| MS | D310-D319 | 55-59 |
| AT | D320-D329 | 60-64 |
| BM | D330-D339 | 65-69 |
| EP | D340-D349 | 70-74 |
| KQ | D350-D359 | 75-79 |
| SC | D360-D369 | 80-84 |
| HY | D370-D379 | 85-89 |
| VI | D380-D389 | 90-94 |

The SPEC §12 table may have gaps in its numbering; rows are numbered by block, not in sequence.

## Review before verify (from 2026-12-08 13:50)

Units push and send "REVIEW <sha>". The coordinator runs a Sonnet review and replies ACCEPT or FIX. The unit applies the FIX list, then runs its ONE full verify and sends "GREEN <sha>" with KPI lines. An ACCEPT plus GREEN goes into the next base verify. Checklist: kit/presubmit.md.

## Added 10 December 2026 19:40 (D1945)
| Unit | Session | Work | Branch |
|---|---|---|---|
| XK | session_01GMTETi2CPriYwq5h5RS5zk | records Rails traces (the only recorder) | claude/orm-unit-xk |
| XL | session_01GMTETiyyjZFKe2t7PsNaMd | fixes the verify 127 association/persistence/querying failures | claude/orm-unit-xl |
| XM | session_01GMTEThkRsboNoDm6XZom4f | builds encryption | claude/orm-unit-xm |
| XN | session_01GMTETicgpSrY2wkMzxDKGh | builds fixtures and pool config | claude/orm-unit-xn |
| XO | session_01GMTETfqdbJeanjNxPwzJLx | Rails fixtures tests (second half) and pool idle-age tracking | claude/orm-unit-xo |
| XP | session_01GMTEThjWoqg3nPDyMjKyYJ | Rails fixtures tests still deferred (takes over from XO) | claude/orm-unit-xp |
| XQ | session_01GMTETi7RuziPcFHC5TukXz | Ruby-only (R09) tests a Rust user can observe; takes over from XM | claude/orm-unit-xq |
