# Verify 142 (base ea036e898, keep-going, 11 Dec 15:50-17:50)

End-of-sprint full run. Stopped at the 2 h limit inside V5 (after all tests had run).

| Suite | Passed | Failed |
|---|---|---|
| conformance-postgres | 271 | 5383 |
| conformance-sqlite-rev | 8654 | 160 |
| conformance-sqlite | 8656 | 158 |
| loco-orm-guide | 483 | 2 |
| loco-orm-macros-postgres | 9 | 0 |
| loco-orm-macros | 9 | 0 |
| loco-orm-postgres | 2703 | 10 |
| loco-orm-sqlite | 783 | 1 |
| loco_rs-sqlite | 0 | 0 |

The conformance-postgres failures are almost all one harness bug: the PG template-build advisory lock was taken in each
binary's own pg_isolate database, so binaries dropped each other's half-built template. Fixed in 2275dd122 (lock taken in
the `postgres` database). The fix phase is split across units (RULINGS.md "FIX PHASE: split runs").
`failing.txt` lists every failing test by suite.
