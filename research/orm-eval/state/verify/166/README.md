# verify 166

- Tested tree: integration 0af645eec (14ce663f6 plus the w4_runner serialization). HEAD holds `git rev-parse HEAD` of the tested tree. This is the rerun of 165 (V4 not run there: ORM_PG_URL unset).
- V0–V4: `verify.sh 165 --through V4` with ORM_PG_URL set, on its own fresh database, 21:31Z→21:51Z (verify-v0-v4.log). All pass. It ran under the number 165 and was renamed 166 here after it exited, so that 165 keeps the failed attempt.
- V5: run as separate parts a–e, bench, kpi12 and clippy, with verify.sh's commands, 21:52Z→23:59Z (v5-parts.log). All pass. A container restart at 23:27Z cut the first bench run short (bench-interrupted.log); PostgreSQL was restarted and bench rerun from the start.

## Results (passed/failed/ignored)

| Suite | Result |
|---|---|
| loco-orm lib + integration, sqlite | 2784/0/2, 58 binaries |
| loco-orm lib + integration, pg | 2784/0/2, 58 binaries |
| loco-orm guide doctests | 621/0/0 |
| loco-orm-macros, sqlite / pg | 7/0/0 / 7/0/0 |
| conformance sqlite | 8905/0/0, 38 binaries |
| conformance sqlite-rev | 8905/0/0, 38 binaries |
| conformance pg, incl. ui | 8905/0/0, 43 binaries |
| perturb | pass (perturb.txt) |
| mutants | 38/38 caught, 12 unviable, shard 0/50 |
| api_scan | 0 violations over 5375 public items |
| repeat ×3 (sqlite conformance) | identical, 8866 lines each |
| loco-rs sqlite / pg (Redis up) | 1524 passed, 0 failed, 49 ignored on both |
| eval | rc 0 |
| bench | rc 0 (rerun) |
| kpi12 apps (sqlite and pg) | every_corpus_app ok, 652 s; 197 apps, 394 runs, 0 known-failing, 0 XPASS |
| strict clippy ×5 | rc 0 (clippy-strict/) |
| fmt check | rc 0 |
