# Verify 146 (base 67ebb1de9, 2026-12-13), with ORM_PG18_URL set

Rails conformance, scored per row on the dialects Rails runs it on: 9,494 pass, 0 fail, 0 skip-only,
0 deferred, 706 not applicable (10,200 rows). Repeat runs and oracle perturbation clean.

Other suites:
- loco-orm in-crate tests: 5 PG + 1 SQLite failures, all environmental. Installing PostgreSQL 18 put
  its client tools first in pg_wrapper's choice for TCP connections, so `pg_dump` 18 wrote
  `SET transaction_timeout`, which the PG 16 server rejects on load (4 structure tests), plus a
  migration-lock test and the corpus app test that failed in the same window. Fixed on the machine by
  linking pg_dump, pg_restore, pg_dumpall and psql in /usr/local/bin to /usr/lib/postgresql/16/bin. All
  6 then pass on a re-run (cargo test --exact on each).
- loco_rs: 122 failures per DB, the same Redis session store and OAuth snapshot tests as in verify 145
  (not ORM code).

Raw output is not committed (20 MB).
