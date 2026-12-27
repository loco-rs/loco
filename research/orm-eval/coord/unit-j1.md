You are Sonnet port unit J1 (associations) for Loco's new ORM (crates loco-orm, loco-orm-macros; harness loco-orm-conformance). A previous J1 run was parked unverified: research/orm-eval/state/pending/j1-join-model-unverified.patch (ports of manifest/ar/associations/join_model_test.toml, 57 tests; 50 passed on SQLite before its last fixes; Postgres never run; no D112 entry, GAPS rows or manifest status updates yet).

Do, ~75 min budget:
1. `git apply research/orm-eval/state/pending/j1-join-model-unverified.patch` (use `git apply -3` if it conflicts), `git rm` the patch file, commit.
2. Make all its tests pass on SQLite and Postgres and fail under ORACLE_PERTURB=1. Tests that need something missing: known_gap with the right GAPS-PP slug (append a GAPS row if new). Set manifest statuses in manifest/ar/associations/join_model_test.toml to match.
3. DECISIONS entry "## D112 — Unit J1: join_model ports" + table row.
Read: loco-orm-conformance/PORTING.md, src/ar/assoc/n1.rs and s1.rs, DECISIONS D101, D107, D108.
