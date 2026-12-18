# verify 166

- Tested tree: integration 0af645eec (14ce663f6 plus the w4_runner serialization). HEAD holds `git rev-parse HEAD` of the tested tree. This is the rerun of 165 (V4 not run there: ORM_PG_URL unset).
- V0–V4: `verify.sh 165 --through V4` with ORM_PG_URL set, on its own fresh database, 21:31Z→21:51Z (verify-v0-v4.log). All pass. It ran under the number 165 and was renamed 166 here after it exited, so that 165 keeps the failed attempt.
- V5 and the post-steps: pending (v5-parts.log).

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
