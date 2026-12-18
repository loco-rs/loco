# verify 164

- Tested tree: integration 8e7b7cab0 (CORE F8b batch + APPS seedvary). HEAD holds `git rev-parse HEAD` of the tested tree. Every step below ran on this one SHA, and no code changed on this branch during the run (commits added only files under this directory).
- This is the F8 + F8b set. Round 1 step 6 reads this run (`round.sh 1 --verify-run 164`), and the traces stay here for it.
- V0–V4: `verify.sh 164 --through V4` with ORM_PG_URL and ORM_KEEP_GOING=1, 07:10Z→07:47Z (verify-v0-v4.log). All pass.
- V5 and the post-steps ran as tracked parts, each under the 2h task limit (v5-parts.log), with verify.sh's own commands. bootstrap.sh ran first (pg, Ruby gems, cargo-mutants, psycopg OK).
- summary.json: the mutation and repeat keys come from mutants.json and repeat-1..3.txt, as on 162/163. kpi.py then ran once.
- round: not run here (maturity phase M1).

## Results (passed/failed/ignored)

| Suite | Result |
|---|---|
| loco-orm lib + integration, sqlite | 2770/0/2, 56 binaries |
| loco-orm lib + integration, pg | 2770/0/2, 56 binaries |
| loco-orm guide doctests (`--doc --features guide`) | 602/0/18 |
| loco-orm-macros, sqlite / pg | 7/0/0 / 7/0/0 |
| conformance sqlite (per unit) | 8905/0/0 |
| conformance sqlite-rev | 8905/0/0 |
| conformance pg, incl. ui | 8905/0/0, 43 binaries |
| perturb | pass (perturb.txt) |
| mutants | 38/38 caught, 12 unviable, shard 0/50 |
| api_scan | 0 violations over 5366 public items |
| repeat ×3 (sqlite conformance) | identical, 8866 lines each |
| loco-rs sqlite / pg | 1104 passed, 0 failed, 48 not run (no Docker) on both |
| eval | rc 0 (no EV tasks yet; KPI 9 unmeasured) |
| bench | rc 0 (KPI 17 in KPI.md) |
| kpi12 apps (sqlite and pg, pg axis is mandatory) | every_corpus_app ok, 549 s; KNOWN_FAILING: geodata pg (jsonb cast) |
| strict clippy ×5 | rc 0 (clippy-strict/summary.txt) |

### Per binary

- conformance pg: querying 426/0/0, querying 425/0/0, migrations 416/0/0, migrations 414/0/0, associations 84/0/0, associations 86/0/0, associations 85/0/0, adapters 925/0/0, misc 980/0/0, querying_relation 864/0/0, persistence 601/0/0, arel 604/0/0, encryption 200/0/0, at_types 63/0/0, transactions 127/0/0, validations 123/0/0, associations_has_one 183/0/0, at_attribute_methods 89/0/0, associations_belongs 232/0/0, associations_autosave 171/0/0, associations_preload 77/0/0, associations_eager 204/0/0, associations_has_many 279/0/0, associations_reflection 102/0/0, associations_through 227/0/0, at_enum 82/0/0, callbacks 87/0/0, associations_nested 116/0/0, associations_habtm 78/0/0, at_attributes 61/0/0, at_forbidden 21/0/0, serialization 101/0/0, vi_attributes 31/0/0, vi_precision 26/0/0, associations_join_model 107/0/0, at_serialized 54/0/0, at_store 42/0/0, loco_orm_conformance 0/0/0, loco_orm_conformance_core 40/0/0, ui 1/0/0, doctests loco_orm_conformance 0/0/0, adapters 70/0/0, misc 1/0/0
- loco-orm sqlite: loco_orm 193/0/2, suite_a 251/0/0, suite_b 43/0/0, suite_b 190/0/0, suite_c 31/0/0, suite_c 161/0/0, suite_d 130/0/0, suite_d 42/0/0, suite_e 179/0/0, suite_f 135/0/0, suite_f 84/0/0, suite_g 323/0/0, suite_h 283/0/0, suite_h 27/0/0, suite_h 2/0/0, suite_i 2/0/0, suite_i 115/0/0, suite_i 12/0/0, suite_i 16/0/0, suite_j 2/0/0, suite_j 190/0/0, suite_j 41/0/0, suite_j 9/0/0, suite_j 5/0/0, suite_k 7/0/0, suite_k 15/0/0, suite_k 34/0/0, suite_k 13/0/0, suite_k 8/0/0, suite_k 13/0/0, suite_k 18/0/0, suite_k 68/0/0, suite_k 8/0/0, suite_k 18/0/0, suite_l 8/0/0, suite_l 7/0/0, suite_l 2/0/0, suite_l 1/0/0, suite_l 5/0/0, suite_l 6/0/0, suite_l 5/0/0, suite_l 5/0/0, suite_l 1/0/0, suite_l 7/0/0, suite_l 10/0/0, suite_l 1/0/0, suite_l 2/0/0, suite_l 4/0/0, suite_l 10/0/0, suite_l 3/0/0, suite_l 3/0/0, suite_l 1/0/0, suite_l 7/0/0, suite_l 11/0/0, suite_l 2/0/0, ui 1/0/0
- loco-orm pg: loco_orm 193/0/2, suite_a 251/0/0, suite_b 43/0/0, suite_b 190/0/0, suite_c 31/0/0, suite_c 161/0/0, suite_d 130/0/0, suite_d 42/0/0, suite_e 179/0/0, suite_f 135/0/0, suite_f 84/0/0, suite_g 323/0/0, suite_h 283/0/0, suite_h 27/0/0, suite_h 2/0/0, suite_i 2/0/0, suite_i 115/0/0, suite_i 12/0/0, suite_i 16/0/0, suite_j 2/0/0, suite_j 190/0/0, suite_j 41/0/0, suite_j 9/0/0, suite_j 5/0/0, suite_k 7/0/0, suite_k 15/0/0, suite_k 34/0/0, suite_k 13/0/0, suite_k 8/0/0, suite_k 13/0/0, suite_k 18/0/0, suite_k 68/0/0, suite_k 8/0/0, suite_k 18/0/0, suite_l 8/0/0, suite_l 7/0/0, suite_l 2/0/0, suite_l 1/0/0, suite_l 5/0/0, suite_l 6/0/0, suite_l 5/0/0, suite_l 5/0/0, suite_l 1/0/0, suite_l 7/0/0, suite_l 10/0/0, suite_l 1/0/0, suite_l 2/0/0, suite_l 4/0/0, suite_l 10/0/0, suite_l 3/0/0, suite_l 3/0/0, suite_l 1/0/0, suite_l 7/0/0, suite_l 11/0/0, suite_l 2/0/0, ui 1/0/0
