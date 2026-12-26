# Verify 151 (base a4ae7f1a3, 2026-12-14): GREEN on the ORM; mutants stopped and partial

Tiers as run: V0 pass, V1 pass, V2 pass (clippy not --strict), V3 pass, V4 fail, V5 fail. No ORM code failure.

Rails conformance: 9,493 of 9,494 applicable pass (10,200 rows, 706 n/a); the 1 is a timing flake (below).
8,905 tests ok on sqlite and sqlite-rev; postgres 8,904 ok, 1 failed. Guide 483 ok, macros 9 ok, guide coverage 346/346.

loco-orm's own tests: SQLite 2,752 passed, 0 failed. PostgreSQL 2,752 passed, 0 failed (kpi12_apps included).

Failures:
1. Conformance PG `secure_password__test_authenticate_by_takes_the_same_amount_of_time_regardless_of_whether_record_is_found`
   (Rails `assert_in_delta` on wall time) failed once under load. Rerun alone 3 times on PG: 3/3 pass (0.43 s).
   A timing flake, not a behaviour difference.
2. V5 mutants: stopped by hand after about 2 h (50 of 197 mutants in shard 0/12). 35 unviable, 3 caught, 12 missed
   (20% of viable). mutants.sh runs only `--lib` tests, so integration tests never see a mutant; the selection is
   too weak and too slow. KPI 5 still unmeasured; needs an integration-test subset per file (protected file, D row).
3. V5 loco_rs suites: 108 failures per DB, all Docker socket missing (testcontainers). Environment only, as in 150.
4. V5 eval: no tasks under state/eval; KPI 9 unmeasured, as before.

Repeat runs: identical (3 x 8,866 lines).
