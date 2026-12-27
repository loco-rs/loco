# Verify 153 (base f4fbc436b, 2026-12-15): GREEN on the ORM; V5 cut off

Tiers as run: V0 pass, V1 pass, V2 pass (clippy not --strict), V3 pass, V4 fail (1 flake), V5 stopped at the 2 h limit in mutants.

V0 had failed in 152 (cae344b01) on three layer violations in test code; f4fbc436b fixes them (`plain_join` moved to `ast`, `exec::CallbackPhase` path).

Conformance: 8,905 ok on sqlite, sqlite-rev and postgres, 0 failed. Guide 483 ok, macros 9 ok, guide coverage 346/346.

loco-orm's own tests: SQLite 2,794 passed, 0 failed. PostgreSQL 2,793 passed, 1 failed.

Failures:
1. PG `st_stress_pg::transfers_conserve_total_under_deadlocks`: `StatementTimeout` while 24 transfers retried
   deadlocks under the parallel PG unit run. Rerun alone 5 times: 5/5 pass. Load flake, not a behaviour difference.
2. V5 mutants: not finished within the time limit. KPI 5 stands on the 15 Dec shard reruns (98.0%, QUALITY-2026-12-12.md).
